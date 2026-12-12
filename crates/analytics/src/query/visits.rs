use super::{BROWSER_VERSION, SOURCE, Scope, scoped};
use crate::error::Result;
use crate::events::unix_millis;
use clickhouse::{Client, Row};
use serde::Deserialize;
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct Visit {
    #[serde(with = "clickhouse::serde::uuid")]
    pub visit_id: Uuid,
    pub visitor_key: u64,
    #[serde(with = "clickhouse::serde::time::datetime64::millis")]
    pub started_at: OffsetDateTime,
    #[serde(with = "clickhouse::serde::time::datetime64::millis")]
    pub ended_at: OffsetDateTime,
    pub pageviews: u64,
    pub custom_events: u64,
    pub entry_page: String,
    pub exit_page: String,
    pub exit_query: String,
    pub source: String,
    pub utm_campaign: String,
    pub country: String,
    pub device: String,
    pub browser: String,
    pub os: String,
}

#[derive(Debug, Clone, PartialEq, Row, Deserialize)]
pub struct VisitEvent {
    #[serde(with = "clickhouse::serde::time::datetime64::millis")]
    pub occurred_at: OffsetDateTime,
    #[serde(rename = "type")]
    pub kind: String,
    pub name: String,
    pub path: String,
    pub query: String,
    pub props: Vec<(String, String)>,
}

pub(super) fn visit_columns() -> String {
    format!(
        "visit_id,
        any(visitor_key) AS visitor_key,
        min(occurred_at) AS started_at,
        max(occurred_at) AS ended_at,
        countIf(type = 'pageview') AS pageviews,
        countIf(type = 'custom') AS custom_events,
        argMinIf(path, (occurred_at, event_id), type = 'pageview') AS entry_page,
        argMaxIf(path, (occurred_at, event_id), type = 'pageview') AS exit_page,
        argMaxIf(query, (occurred_at, event_id), type = 'pageview') AS exit_query,
        any({SOURCE}) AS source,
        any(utm_campaign) AS utm_campaign,
        any(country) AS country,
        any(device) AS device,
        any({BROWSER_VERSION}) AS browser,
        any(os) AS os"
    )
}

/// Les visites ayant au moins un événement dans le périmètre, de la plus récente à la plus ancienne.
/// Une visite retenue est décrite en entier, y compris ses événements hors filtre.
///
/// Sans `include_instant`, les visites de 0 s sont écartées (voir [`INSTANT`]).
pub async fn visits(
    client: &Client,
    scope: &Scope,
    include_instant: bool,
    limit: u64,
    offset: u64,
) -> Result<Vec<Visit>> {
    let having = if include_instant {
        String::new()
    } else {
        format!("HAVING NOT ({INSTANT})")
    };
    let sql = format!(
        "SELECT {columns}
        FROM events FINAL
        WHERE {VISITS_IN_SCOPE}
        GROUP BY visit_id
        {having}
        ORDER BY started_at DESC, visit_id
        LIMIT {{limit:UInt64}} OFFSET {{offset:UInt64}}",
        columns = visit_columns(),
    );

    Ok(scoped(client, &sql, scope)?
        .param("limit", limit)
        .param("offset", offset)
        .fetch_all()
        .await?)
}

/// Une visite de 0 s tient en un seul instant, sans événement personnalisé : souvent un robot ou un
/// départ immédiat. Un événement personnalisé, envoyé après un geste ou par le serveur du site,
/// prouve une vraie activité, même s'il est seul.
const INSTANT: &str = "max(occurred_at) = min(occurred_at) AND countIf(type = 'custom') = 0";

/// Le nombre de visites de 0 s du périmètre, que `visits` écarte par défaut.
pub async fn instant_visits_count(client: &Client, scope: &Scope) -> Result<u64> {
    let sql = format!(
        "SELECT count() FROM (
            SELECT visit_id
            FROM events FINAL
            WHERE {VISITS_IN_SCOPE}
            GROUP BY visit_id
            HAVING {INSTANT}
        )"
    );

    Ok(scoped(client, &sql, scope)?.fetch_one().await?)
}

/// Supprime les visites de 0 s du périmètre et renvoie leur nombre.
pub async fn delete_instant_visits(client: &Client, scope: &Scope) -> Result<u64> {
    let sql = format!(
        "SELECT toString(visit_id)
        FROM events FINAL
        WHERE {VISITS_IN_SCOPE}
        GROUP BY visit_id
        HAVING {INSTANT}"
    );
    let visit_ids: Vec<String> = scoped(client, &sql, scope)?.fetch_all().await?;
    if visit_ids.is_empty() {
        return Ok(0);
    }

    client
        .query("DELETE FROM events WHERE site_id = {site_id:UInt64} AND visit_id IN {visit_ids:Array(UUID)}")
        .param("site_id", scope.site_id)
        .param("visit_ids", &visit_ids)
        .execute()
        .await?;

    Ok(visit_ids.len() as u64)
}

const VISITS_IN_SCOPE: &str = "site_id = {site_id:UInt64}
    AND occurred_at >= toDateTime64({from:String}, 3, 'UTC') - INTERVAL 1 DAY
    AND occurred_at < toDateTime64({to:String}, 3, 'UTC') + INTERVAL 2 DAY
    AND visit_id IN (SELECT visit_id FROM events FINAL WHERE __SCOPE__)";

pub async fn visit(client: &Client, site_id: u64, visit_id: Uuid) -> Result<Option<Visit>> {
    let sql = format!(
        "SELECT {columns}
        FROM events FINAL
        WHERE site_id = {{site_id:UInt64}} AND visit_id = {{visit_id:UUID}}
        GROUP BY visit_id",
        columns = visit_columns(),
    );

    Ok(client
        .query(&sql)
        .param("site_id", site_id)
        .param("visit_id", visit_id.to_string())
        .fetch_optional()
        .await?)
}

/// Le parcours d'une visite : ses pages vues et événements dans l'ordre.
pub async fn visit_events(client: &Client, site_id: u64, visit_id: Uuid) -> Result<Vec<VisitEvent>> {
    Ok(client
        .query(
            "SELECT occurred_at, type, name, path, query, props
            FROM events FINAL
            WHERE site_id = {site_id:UInt64} AND visit_id = {visit_id:UUID}
            ORDER BY occurred_at, event_id",
        )
        .param("site_id", site_id)
        .param("visit_id", visit_id.to_string())
        .fetch_all()
        .await?)
}

/// Les visites portant la même clé visiteur. La clé change chaque jour (sel quotidien) : elles
/// appartiennent donc toutes à la journée de `visit`, sans lien possible avec les autres jours.
pub async fn visitor_visits(client: &Client, site_id: u64, visit: &Visit) -> Result<Vec<Visit>> {
    let sql = format!(
        "SELECT {columns}
        FROM events FINAL
        WHERE site_id = {{site_id:UInt64}}
          AND events.visitor_key = {{visitor_key:UInt64}}
          AND occurred_at >= fromUnixTimestamp64Milli({{around:Int64}}, 'UTC') - INTERVAL 1 DAY
          AND occurred_at < fromUnixTimestamp64Milli({{around:Int64}}, 'UTC') + INTERVAL 1 DAY
        GROUP BY visit_id
        ORDER BY started_at, visit_id",
        columns = visit_columns(),
    );

    Ok(client
        .query(&sql)
        .param("site_id", site_id)
        .param("visitor_key", visit.visitor_key)
        .param("around", unix_millis(visit.started_at))
        .fetch_all()
        .await?)
}
