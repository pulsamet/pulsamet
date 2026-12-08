mod lists;
mod realtime;
mod slots;
mod summary;
mod timeseries;
mod visits;

pub use lists::{
    CustomEvent, Dimension, EventOccurrence, EventProperty, PageList, Ranked, breakdown, custom_events,
    event_occurrences, event_properties, pages,
};
pub use realtime::{MinuteActivity, RecentEvent, active_visitors, active_visits, activity_per_minute, recent_events};
pub use slots::{SlotVisits, visits_per_slot};
pub use summary::{Summary, summary};
pub use timeseries::{Interval, Point, timeseries};
pub use visits::{
    Visit, VisitEvent, delete_instant_visits, instant_visits_count, visit, visit_events, visitor_visits, visits,
};

use crate::error::{Error, Result};
use clickhouse::Client;
use clickhouse::query::Query;
use time::Date;

const SCOPE_TOKEN: &str = "__SCOPE__";

/// Provenance d'une visite : le domaine référent, sinon la source UTM (un lien raccourci ou une
/// redirection ne transmet pas de référent), sinon « Direct ».
pub(crate) const SOURCE: &str =
    "multiIf(referrer_domain != '', referrer_domain, utm_source != '', utm_source, 'Direct')";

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
    /// Domaine référent, source UTM à défaut, ou « Direct » sans l'un ni l'autre.
    pub source: Option<String>,
    pub country: Option<String>,
    pub device: Option<String>,
    pub browser: Option<String>,
    /// Navigateur et version majeure, sous la forme « Chrome 131 ».
    pub browser_version: Option<String>,
    pub os: Option<String>,
    pub utm_source: Option<String>,
    pub utm_medium: Option<String>,
    pub utm_campaign: Option<String>,
    pub utm_term: Option<String>,
    pub utm_content: Option<String>,
}

impl Filters {
    /// Filtres d'égalité stricte : expression SQL, nom du paramètre et valeur.
    fn exact_matches(&self) -> [(&'static str, &'static str, Option<&String>); 12] {
        [
            ("path", "page", self.page.as_ref()),
            (SOURCE, "source", self.source.as_ref()),
            ("country", "country", self.country.as_ref()),
            ("device", "device", self.device.as_ref()),
            ("browser", "browser", self.browser.as_ref()),
            (BROWSER_VERSION, "browser_version", self.browser_version.as_ref()),
            ("os", "os", self.os.as_ref()),
            ("utm_source", "utm_source", self.utm_source.as_ref()),
            ("utm_medium", "utm_medium", self.utm_medium.as_ref()),
            ("utm_campaign", "utm_campaign", self.utm_campaign.as_ref()),
            ("utm_term", "utm_term", self.utm_term.as_ref()),
            ("utm_content", "utm_content", self.utm_content.as_ref()),
        ]
    }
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
        "site_id = {site_id:UInt64}".to_owned(),
        "occurred_at >= toDateTime64({from:String}, 3, 'UTC') - INTERVAL 1 DAY".to_owned(),
        "occurred_at < toDateTime64({to:String}, 3, 'UTC') + INTERVAL 2 DAY".to_owned(),
        "toDate(occurred_at, {tz:String}) BETWEEN toDate({from:String}) AND toDate({to:String})".to_owned(),
    ];
    let exact_matches = filters.exact_matches();
    for (expression, name, value) in &exact_matches {
        if value.is_some() {
            conditions.push(format!("{expression} = {{{name}:String}}"));
        }
    }

    let mut query = client
        .query(&sql.replace(SCOPE_TOKEN, &conditions.join(" AND ")))
        .param("site_id", scope.site_id)
        .param("from", scope.range.from.to_string())
        .param("to", scope.range.to.to_string())
        .param("tz", &scope.range.timezone)
        .param("engagement", &scope.engagement_events);
    for (_, name, value) in exact_matches {
        if let Some(value) = value {
            query = query.param(name, value);
        }
    }
    Ok(query)
}
