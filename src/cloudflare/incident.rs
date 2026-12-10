//! Ce que Cloudflare a vu pendant un incident : requêtes, erreurs 5xx dont 52x, événements bloqués,
//! par créneaux de 15 minutes comme l'estimation des visites perdues. Des faits, jamais une cause.

use std::collections::{BTreeMap, HashMap};

use laravel::time::tz::TimeZone;
use pulsamet_cloudflare::{Point, bounds, series};
use serde_json::{Value, json};

use crate::cloudflare::state;
use crate::models::{Monitor, MonitorIncident, Site};
use crate::monitoring::impact::{SLOT_SECONDS, shift_weeks};
use crate::monitoring::now;
use crate::services::clickhouse::Clickhouse;

const MARGIN_SECONDS: i64 = 30 * 60;
const REFERENCE_WEEKS: i64 = 4;
const MAX_DURATION_SECONDS: i64 = 14 * 24 * 3600;

pub const CODES: [(&str, &str); 8] = [
    ("520", "réponse inattendue du serveur d'origine"),
    ("521", "serveur d'origine injoignable"),
    ("522", "délai de connexion au serveur d'origine dépassé"),
    ("523", "serveur d'origine inaccessible"),
    ("524", "délai de réponse du serveur d'origine dépassé"),
    ("525", "échec de la négociation TLS avec le serveur d'origine"),
    ("526", "certificat TLS du serveur d'origine invalide"),
    ("527", "erreur de connexion avec le serveur d'origine"),
];

/// `None` si le moniteur n'a pas de site ou si le site n'a aucune donnée Cloudflare.
pub async fn for_incident(
    clickhouse: &Clickhouse,
    monitor: &Monitor,
    incident: &MonitorIncident,
) -> laravel::Result<Option<Value>> {
    let Some(site_id) = monitor.site_id else {
        return Ok(None);
    };
    let Some(site) = Site::find(site_id).await? else {
        return Ok(None);
    };
    if state(site.id).await?.is_none() {
        return Ok(None);
    }
    let client = clickhouse.client();
    let id = site.id.cast_unsigned();
    let Some(known) = bounds(client, id).await? else {
        return Ok(None);
    };
    let Ok(tz) = TimeZone::get(&site.timezone) else {
        return Ok(None);
    };

    let start = incident.first_failure_at.as_second();
    let end = incident.ended_at.unwrap_or_else(now).as_second();
    if end - start > MAX_DURATION_SECONDS {
        return Ok(Some(
            json!({ "available": false, "reason": "Incident trop long pour être détaillé ici." }),
        ));
    }

    let (from, to) = window(start, end);
    let slots = slot_starts(from, to);
    let step = SLOT_SECONDS as u32;
    let requests = series(client, id, "requests", from, to, step).await?;
    let visits = series(client, id, "visits", from, to, step).await?;
    let status = series(client, id, "status", from, to, step).await?;
    let actions = series(client, id, "action", from, to, step).await?;

    let reference_from = shift(from, REFERENCE_WEEKS, &tz);
    let reference = if known.first <= reference_from {
        let before = shift(to, 1, &tz);
        Some((
            series(client, id, "requests", reference_from, before, step).await?,
            series(client, id, "visits", reference_from, before, step).await?,
            series(client, id, "status", reference_from, before, step).await?,
        ))
    } else {
        None
    };

    let is_52x = |dimension: &str| CODES.iter().any(|(code, _)| *code == dimension);
    let values = |points: &[Point], keep: &dyn Fn(&str) -> bool| per_slot(points, &slots, keep);
    let series_json = |values: Vec<Option<u64>>, reference: Option<Vec<Option<f64>>>| json!({ "values": values, "reference": reference });
    let reference_of = |points: &[Point], keep: &dyn Fn(&str) -> bool| {
        average_reference(&by_slot(points, keep), &slots, |slot, weeks| shift(slot, weeks, &tz))
    };

    let requests_values = values(&requests, &|dimension| dimension.is_empty());
    let visits_values = values(&visits, &|dimension| dimension.is_empty());
    let errors_5xx = values(&status, &|dimension| dimension == "5xx");
    let errors_52x = values(&status, &is_52x);
    let blocked = values(&actions, &|dimension| dimension == "block");

    let during = Totals {
        requests: total_during(&requests_values, &slots, start, end),
        visits: total_during(&visits_values, &slots, start, end),
        errors_5xx: total_during(&errors_5xx, &slots, start, end),
        errors_52x: total_during(&errors_52x, &slots, start, end),
        blocked: total_during(&blocked, &slots, start, end),
        codes: codes_during(&status, &slots, start, end),
    };

    Ok(Some(json!({
        "available": true,
        "slotMinutes": SLOT_SECONDS / 60,
        "referenceWeeks": REFERENCE_WEEKS,
        "slots": slots.iter().map(|slot| slot * 1000).collect::<Vec<_>>(),
        "series": {
            "requests": series_json(
                requests_values,
                reference.as_ref().map(|(requests, ..)| reference_of(requests, &|dimension| dimension.is_empty())),
            ),
            "visits": series_json(
                visits_values,
                reference.as_ref().map(|(_, visits, _)| reference_of(visits, &|dimension| dimension.is_empty())),
            ),
            "errors5xx": series_json(
                errors_5xx,
                reference.as_ref().map(|(.., status)| reference_of(status, &|dimension| dimension == "5xx")),
            ),
            "errors52x": series_json(errors_52x, None),
            "blocked": series_json(blocked, None),
        },
        "during": {
            "requests": during.requests,
            "visits": during.visits,
            "errors5xx": during.errors_5xx,
            "errors52x": during.errors_52x,
            "blocked": during.blocked,
        },
        "facts": facts(&during),
        "notice": "Les requêtes Cloudflare ne sont pas des visites. Les chiffres couvrent les créneaux de 15 minutes qui touchent l'incident.",
    })))
}

fn shift(at_seconds: i64, weeks: i64, tz: &TimeZone) -> i64 {
    shift_weeks(at_seconds * 1000, weeks, tz) / 1000
}

/// Fenêtre de l'incident élargie de 30 minutes de chaque côté, alignée sur les créneaux.
pub fn window(start: i64, end: i64) -> (i64, i64) {
    let from = start - MARGIN_SECONDS;
    let to = end + MARGIN_SECONDS;

    (
        from - from.rem_euclid(SLOT_SECONDS),
        to + (SLOT_SECONDS - to.rem_euclid(SLOT_SECONDS)) % SLOT_SECONDS,
    )
}

pub fn slot_starts(from: i64, to: i64) -> Vec<i64> {
    (from..to).step_by(SLOT_SECONDS as usize).collect()
}

/// Somme des dimensions retenues par créneau de départ. Un créneau sans aucune ligne n'y figure pas :
/// c'est un trou. Un créneau présent sans la dimension demandée vaut zéro, la répartition étant complète.
fn by_slot(points: &[Point], keep: &dyn Fn(&str) -> bool) -> HashMap<i64, u64> {
    let mut by_slot: HashMap<i64, u64> = HashMap::new();
    for point in points {
        let value = by_slot.entry(point.at).or_default();
        if keep(&point.dimension) {
            *value += point.value;
        }
    }

    by_slot
}

pub fn per_slot(points: &[Point], slots: &[i64], keep: &dyn Fn(&str) -> bool) -> Vec<Option<u64>> {
    let by_slot = by_slot(points, keep);

    slots.iter().map(|slot| by_slot.get(slot).copied()).collect()
}

/// Moyenne, créneau par créneau, des mêmes heures locales des semaines précédentes. Une semaine sans
/// donnée ne compte pas : elle n'est pas un zéro.
pub fn average_reference(
    history: &HashMap<i64, u64>,
    slots: &[i64],
    shifted: impl Fn(i64, i64) -> i64,
) -> Vec<Option<f64>> {
    slots
        .iter()
        .map(|slot| {
            let weeks: Vec<u64> = (1..=REFERENCE_WEEKS)
                .filter_map(|weeks| history.get(&shifted(*slot, weeks)).copied())
                .collect();
            if weeks.is_empty() {
                return None;
            }
            let mean = weeks.iter().sum::<u64>() as f64 / weeks.len() as f64;

            Some((mean * 10.0).round() / 10.0)
        })
        .collect()
}

fn touches(slot: i64, start: i64, end: i64) -> bool {
    slot < end.max(start + 1) && slot + SLOT_SECONDS > start
}

/// Somme des créneaux qui touchent l'incident, `None` si aucun n'a de donnée.
pub fn total_during(values: &[Option<u64>], slots: &[i64], start: i64, end: i64) -> Option<u64> {
    values
        .iter()
        .zip(slots)
        .filter(|(_, slot)| touches(**slot, start, end))
        .filter_map(|(value, _)| *value)
        .reduce(|sum, value| sum + value)
}

fn codes_during(status: &[Point], slots: &[i64], start: i64, end: i64) -> BTreeMap<&'static str, u64> {
    let mut codes = BTreeMap::new();
    for point in status {
        let Some((code, _)) = CODES.iter().find(|(code, _)| *code == point.dimension) else {
            continue;
        };
        if slots.contains(&point.at) && touches(point.at, start, end) {
            *codes.entry(*code).or_default() += point.value;
        }
    }

    codes
}

pub struct Totals {
    pub requests: Option<u64>,
    pub visits: Option<u64>,
    pub errors_5xx: Option<u64>,
    pub errors_52x: Option<u64>,
    pub blocked: Option<u64>,
    pub codes: BTreeMap<&'static str, u64>,
}

pub fn facts(during: &Totals) -> Vec<String> {
    let mut facts = Vec::new();

    let mut codes: Vec<_> = during.codes.iter().filter(|(_, count)| **count > 0).collect();
    codes.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (code, count) in codes {
        let meaning = CODES
            .iter()
            .find(|(known, _)| known == code)
            .map_or("", |(_, text)| text);
        facts.push(format!(
            "Cloudflare a renvoyé {} {} {code} pendant la panne ({meaning}).",
            spaced(*count),
            plural(*count, "erreur", "erreurs"),
        ));
    }

    let others = during
        .errors_5xx
        .unwrap_or_default()
        .saturating_sub(during.errors_52x.unwrap_or_default());
    if others > 0 {
        facts.push(format!(
            "Cloudflare a renvoyé {} autre{} 5xx pendant la panne.",
            spaced(others),
            if others > 1 { "s erreurs" } else { " erreur" },
        ));
    }
    if during.errors_5xx == Some(0) {
        facts.push("Cloudflare n'a renvoyé aucune erreur 5xx pendant la panne.".to_owned());
    }
    if let Some(blocked) = during.blocked.filter(|blocked| *blocked > 0) {
        facts.push(format!(
            "Cloudflare a bloqué {} {} pendant la panne.",
            spaced(blocked),
            plural(blocked, "requête", "requêtes"),
        ));
    }
    if during.requests.is_none() && during.errors_5xx.is_none() {
        facts.push("Aucune donnée Cloudflare n'a été reçue pendant la panne.".to_owned());
    }

    facts
}

fn plural(count: u64, one: &'static str, many: &'static str) -> &'static str {
    if count > 1 { many } else { one }
}

/// Séparateur de milliers : espace insécable.
pub fn spaced(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push('\u{a0}');
        }
        out.push(digit);
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(at: i64, dimension: &str, value: u64) -> Point {
        Point {
            at,
            dimension: dimension.to_owned(),
            value,
            estimated: false,
        }
    }

    #[test]
    fn the_window_adds_half_an_hour_on_each_side_and_aligns_on_slots() {
        assert_eq!(window(10_000, 10_700), (8100, 12_600));
        assert_eq!(window(10_800, 12_600), (9000, 14_400));
    }

    #[test]
    fn a_slot_without_rows_is_a_gap_and_a_present_slot_without_the_code_is_zero() {
        let slots = [0, 900, 1800];
        let status = [point(0, "2xx", 50), point(900, "5xx", 4), point(900, "521", 4)];

        assert_eq!(per_slot(&status, &slots, &|d| d == "5xx"), vec![Some(0), Some(4), None]);
    }

    #[test]
    fn the_reference_averages_only_the_weeks_that_have_data() {
        let week = 7 * 24 * 3600;
        let history = HashMap::from([(1000 - week, 10), (1000 - 2 * week, 20), (1000 - 3 * week, 0)]);

        let reference = average_reference(&history, &[1000, 1900], |slot, weeks| slot - weeks * week);

        assert_eq!(reference, vec![Some(10.0), None]);
    }

    #[test]
    fn the_incident_totals_count_the_slots_that_touch_it() {
        let slots = [0, 900, 1800, 2700];
        let values = [Some(1), Some(10), None, Some(100)];

        assert_eq!(total_during(&values, &slots, 1000, 1900), Some(10));
        assert_eq!(total_during(&values, &slots, 1800, 2000), None);
        assert_eq!(total_during(&values, &slots, 800, 2800), Some(111));
    }

    #[test]
    fn facts_state_the_errors_without_a_cause() {
        let during = Totals {
            requests: Some(9000),
            visits: None,
            errors_5xx: Some(1300),
            errors_52x: Some(1240),
            blocked: Some(1),
            codes: BTreeMap::from([("521", 1240)]),
        };

        assert_eq!(
            facts(&during),
            vec![
                "Cloudflare a renvoyé 1\u{a0}240 erreurs 521 pendant la panne (serveur d'origine injoignable).",
                "Cloudflare a renvoyé 60 autres erreurs 5xx pendant la panne.",
                "Cloudflare a bloqué 1 requête pendant la panne.",
            ]
        );
    }
}
