mod lists;
mod realtime;
mod summary;
mod timeseries;

pub use lists::{
    CustomEvent, Dimension, EventProperty, PageList, Ranked, breakdown, custom_events, event_properties, pages,
};
pub use realtime::{RecentEvent, active_visitors, pageviews_per_minute, recent_events};
pub use summary::{Summary, summary};
pub use timeseries::{Interval, Point, timeseries};

use crate::error::{Error, Result};
use clickhouse::Client;
use clickhouse::query::Query;
use time::Date;

const SCOPE_TOKEN: &str = "__SCOPE__";

/// Libellé d'une version de navigateur, par exemple « Chrome 131 », partagé par la répartition et le filtre.
pub(crate) const BROWSER_VERSION: &str = "if(browser_version = '', browser, concat(browser, ' ', browser_version))";

#[derive(Debug, Clone)]
pub struct Range {
    pub from: Date,
    pub to: Date,
    pub timezone: String,
}

#[derive(Debug, Clone, Default)]
pub struct Filters {
    pub page: Option<String>,
    /// "Direct" désigne un accès sans domaine référent.
    pub source: Option<String>,
    pub country: Option<String>,
    pub device: Option<String>,
    pub browser: Option<String>,
    /// Navigateur et version majeure, sous la forme « Chrome 131 ».
    pub browser_version: Option<String>,
    pub os: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Scope {
    pub site_id: u64,
    pub range: Range,
    pub filters: Filters,
    pub engagement_events: Vec<String>,
}

impl Range {
    pub fn is_single_day(&self) -> bool {
        self.from == self.to
    }

    fn validate(&self) -> Result<()> {
        let valid_zone = !self.timezone.is_empty()
            && self
                .timezone
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '/' | '+' | '-'));
        if !valid_zone {
            return Err(Error::InvalidTimezone(self.timezone.clone()));
        }
        if self.from > self.to {
            return Err(Error::InvalidRange);
        }
        Ok(())
    }
}

/// Prépare une requête dont le jeton `__SCOPE__` est remplacé par les conditions du périmètre.
///
/// Les bornes UTC élargies d'un jour permettent le filtrage par partition ; le filtre exact
/// se fait sur la date locale du site.
pub(crate) fn scoped(client: &Client, sql: &str, scope: &Scope) -> Result<Query> {
    scope.range.validate()?;
    let filters = &scope.filters;
    let mut conditions = vec![
        "site_id = {site_id:UInt64}",
        "occurred_at >= toDateTime64({from:String}, 3, 'UTC') - INTERVAL 1 DAY",
        "occurred_at < toDateTime64({to:String}, 3, 'UTC') + INTERVAL 2 DAY",
        "toDate(occurred_at, {tz:String}) BETWEEN toDate({from:String}) AND toDate({to:String})",
    ];
    if filters.page.is_some() {
        conditions.push("path = {page:String}");
    }
    match filters.source.as_deref() {
        Some("Direct") => conditions.push("referrer_domain = ''"),
        Some(_) => conditions.push("referrer_domain = {source:String}"),
        None => {}
    }
    if filters.country.is_some() {
        conditions.push("country = {country:String}");
    }
    if filters.device.is_some() {
        conditions.push("device = {device:String}");
    }
    if filters.browser.is_some() {
        conditions.push("browser = {browser:String}");
    }
    let browser_version_condition = format!("{BROWSER_VERSION} = {{browser_version:String}}");
    if filters.browser_version.is_some() {
        conditions.push(&browser_version_condition);
    }
    if filters.os.is_some() {
        conditions.push("os = {os:String}");
    }

    let mut query = client
        .query(&sql.replace(SCOPE_TOKEN, &conditions.join(" AND ")))
        .param("site_id", scope.site_id)
        .param("from", scope.range.from.to_string())
        .param("to", scope.range.to.to_string())
        .param("tz", &scope.range.timezone)
        .param("engagement", &scope.engagement_events);
    if let Some(page) = &filters.page {
        query = query.param("page", page);
    }
    if let Some(source) = filters.source.as_deref().filter(|s| *s != "Direct") {
        query = query.param("source", source);
    }
    if let Some(country) = &filters.country {
        query = query.param("country", country);
    }
    if let Some(device) = &filters.device {
        query = query.param("device", device);
    }
    if let Some(browser) = &filters.browser {
        query = query.param("browser", browser);
    }
    if let Some(browser_version) = &filters.browser_version {
        query = query.param("browser_version", browser_version);
    }
    if let Some(os) = &filters.os {
        query = query.param("os", os);
    }
    Ok(query)
}
