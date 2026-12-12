use super::{BROWSER_VERSION, SOURCE, Scope, scoped};
use crate::error::Result;
use clickhouse::{Client, Row};
use serde::Deserialize;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct Ranked {
    pub value: String,
    pub visitors: u64,
    pub visits: u64,
    pub pageviews: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageList {
    Top,
    Entry,
    Exit,
    /// Pages vues avec des paramètres : une ligne par adresse complète.
    WithQuery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    Source,
    UtmSource,
    UtmMedium,
    UtmCampaign,
    UtmTerm,
    UtmContent,
    Browser,
    BrowserVersion,
    Os,
    Device,
    Country,
    Language,
}

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct CustomEvent {
    pub name: String,
    pub occurrences: u64,
    pub visitors: u64,
}

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct EventProperty {
    pub key: String,
    pub value: String,
    pub occurrences: u64,
    /// Occurrences de l'événement portant cette propriété, quelle qu'en soit la valeur.
    pub key_occurrences: u64,
    pub key_values: u64,
}

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct EventOccurrence {
    #[serde(with = "clickhouse::serde::time::datetime64::millis")]
    pub occurred_at: OffsetDateTime,
    pub path: String,
    pub query: String,
    #[serde(with = "clickhouse::serde::uuid")]
    pub visit_id: Uuid,
    pub props: Vec<(String, String)>,
}

impl Dimension {
    fn expression(self) -> &'static str {
        match self {
            Self::Source => SOURCE,
            Self::UtmSource => "utm_source",
            Self::UtmMedium => "utm_medium",
            Self::UtmCampaign => "utm_campaign",
            Self::UtmTerm => "utm_term",
            Self::UtmContent => "utm_content",
            Self::Browser => "browser",
            Self::BrowserVersion => BROWSER_VERSION,
            Self::Os => "os",
            Self::Device => "device",
            Self::Country => "country",
            Self::Language => "language",
        }
    }

    fn hides_empty_values(self) -> bool {
        matches!(
            self,
            Self::UtmSource | Self::UtmMedium | Self::UtmCampaign | Self::UtmTerm | Self::UtmContent
        )
    }
}

/// Pour les pages d'entrée et de sortie, `pageviews` vaut le nombre de visites concernées.
pub async fn pages(client: &Client, scope: &Scope, list: PageList, limit: u64) -> Result<Vec<Ranked>> {
    let sql = match list {
        PageList::Top => TOP_PAGES.to_string(),
        PageList::Entry => edge_pages("argMin"),
        PageList::Exit => edge_pages("argMax"),
        PageList::WithQuery => PAGES_WITH_QUERY.to_string(),
    };
    Ok(scoped(client, &sql, scope)?.param("limit", limit).fetch_all().await?)
}

const TOP_PAGES: &str = "
SELECT path AS value, uniqExact(visitor_key) AS visitors, uniqExact(visit_id) AS visits, count() AS pageviews
FROM events FINAL
WHERE __SCOPE__ AND type = 'pageview'
GROUP BY path
ORDER BY pageviews DESC, value
LIMIT {limit:UInt64}";

// `??` : le client ClickHouse réserve `?` aux valeurs liées.
const PAGES_WITH_QUERY: &str = "
SELECT concat(path, '??', query) AS value, uniqExact(visitor_key) AS visitors, uniqExact(visit_id) AS visits, count() AS pageviews
FROM events FINAL
WHERE __SCOPE__ AND type = 'pageview' AND query != ''
GROUP BY value
ORDER BY pageviews DESC, value
LIMIT {limit:UInt64}";

fn edge_pages(pick: &str) -> String {
    format!(
        "SELECT value, uniqExact(visitor_key) AS visitors, count() AS visits, count() AS pageviews
        FROM (
            SELECT any(visitor_key) AS visitor_key, {pick}(path, (occurred_at, event_id)) AS value
            FROM events FINAL
            WHERE __SCOPE__ AND type = 'pageview'
            GROUP BY visit_id
        )
        GROUP BY value
        ORDER BY visits DESC, value
        LIMIT {{limit:UInt64}}"
    )
}

pub async fn breakdown(client: &Client, scope: &Scope, dimension: Dimension, limit: u64) -> Result<Vec<Ranked>> {
    let expression = dimension.expression();
    let non_empty = if dimension.hides_empty_values() {
        format!("AND {expression} != ''")
    } else {
        String::new()
    };
    let sql = format!(
        "SELECT {expression} AS value,
            uniqExact(visitor_key) AS visitors,
            uniqExact(visit_id) AS visits,
            countIf(type = 'pageview') AS pageviews
        FROM events FINAL
        WHERE __SCOPE__ {non_empty}
        GROUP BY value
        ORDER BY visitors DESC, value
        LIMIT {{limit:UInt64}}"
    );
    Ok(scoped(client, &sql, scope)?.param("limit", limit).fetch_all().await?)
}

pub async fn custom_events(client: &Client, scope: &Scope, limit: u64) -> Result<Vec<CustomEvent>> {
    const SQL: &str = "
        SELECT name, count() AS occurrences, uniqExact(visitor_key) AS visitors
        FROM events FINAL
        WHERE __SCOPE__ AND type = 'custom'
        GROUP BY name
        ORDER BY occurrences DESC, name
        LIMIT {limit:UInt64}";
    Ok(scoped(client, SQL, scope)?.param("limit", limit).fetch_all().await?)
}

/// Les valeurs les plus fréquentes de chaque propriété de l'événement, `per_key` au plus par propriété.
pub async fn event_properties(client: &Client, scope: &Scope, name: &str, per_key: u64) -> Result<Vec<EventProperty>> {
    const SQL: &str = "
        SELECT
            key,
            value,
            count() AS occurrences,
            sum(count()) OVER (PARTITION BY key) AS key_occurrences,
            count() OVER (PARTITION BY key) AS key_values
        FROM events FINAL
        ARRAY JOIN mapKeys(props) AS key, mapValues(props) AS value
        WHERE __SCOPE__ AND type = 'custom' AND name = {event_name:String}
        GROUP BY key, value
        ORDER BY key_occurrences DESC, key, occurrences DESC, value
        LIMIT {per_key:UInt64} BY key";
    Ok(scoped(client, SQL, scope)?
        .param("event_name", name)
        .param("per_key", per_key)
        .fetch_all()
        .await?)
}

/// Les dernières occurrences de l'événement, avec leurs propriétés et la session qui les porte.
pub async fn event_occurrences(client: &Client, scope: &Scope, name: &str, limit: u64) -> Result<Vec<EventOccurrence>> {
    const SQL: &str = "
        SELECT occurred_at, path, query, visit_id, props
        FROM events FINAL
        WHERE __SCOPE__ AND type = 'custom' AND name = {event_name:String}
        ORDER BY occurred_at DESC, event_id
        LIMIT {limit:UInt64}";
    Ok(scoped(client, SQL, scope)?
        .param("event_name", name)
        .param("limit", limit)
        .fetch_all()
        .await?)
}
