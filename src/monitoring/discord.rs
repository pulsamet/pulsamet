//! Mise en forme des messages pour Discord : un embed coloré par événement, lisible d'un coup d'œil.
//!
//! Les dates passent par la syntaxe `<t:secondes:format>` de Discord, qui les affiche dans le
//! fuseau horaire de chaque lecteur.

use laravel::time::Timestamp;
use serde_json::{Map, Value, json};

use crate::monitoring::digest::{self, CloudflareWeek, Digest, SiteReport, Week};
use crate::monitoring::scheduler::SLOW_CHECKS_TO_CHANGE;

const RED: u32 = 0xE5484D;
const GREEN: u32 = 0x30A46C;
const ORANGE: u32 = 0xF76B15;
const AMBER: u32 = 0xFFC53D;
const VIOLET: u32 = 0x6D4AD4;

const TITLE_LIMIT: usize = 256;
const DESCRIPTION_LIMIT: usize = 4096;
const FIELD_LIMIT: usize = 1024;
const MAX_EMBEDS: usize = 10;
const MESSAGE_LIMIT: usize = 6000;
const SITE_DESCRIPTION_LIMIT: usize = 1200;

struct Embed {
    color: u32,
    title: String,
    description: String,
    fields: Vec<(&'static str, Option<String>)>,
}

/// Corps du webhook Discord pour une alerte, à partir de la charge utile de l'outbox.
pub fn alert(payload: &Value) -> Value {
    let name = payload["monitor"]["name"].as_str().unwrap_or("Moniteur");
    let target = payload["monitor"]["target"].as_str().map(str::to_owned);

    let embed = match payload["event"].as_str().unwrap_or_default() {
        "monitor.down" => {
            let incident = &payload["incident"];

            Embed {
                color: RED,
                title: format!("🔴 {name} est indisponible"),
                description: incident["explanation"]
                    .as_str()
                    .map(|explanation| format!("{explanation}."))
                    .unwrap_or_default(),
                fields: vec![
                    ("Cible", target),
                    ("Début de la panne", instant(&incident["first_failure_at"], 'f')),
                    ("Tentatives", number(&incident["attempts"], "")),
                    ("Code HTTP", number(&incident["status_code"], "")),
                    ("Visiteurs actifs", number(&payload["visitors"]["active"], "")),
                ],
            }
        }
        "monitor.up" => {
            let incident = &payload["incident"];

            Embed {
                color: GREEN,
                title: format!("🟢 {name} est rétabli"),
                description: "Le service répond de nouveau.".to_owned(),
                fields: vec![
                    ("Cible", target),
                    (
                        "Durée de la panne",
                        incident["duration_seconds"]
                            .as_i64()
                            .map(|seconds| digest::duration(seconds * 1000)),
                    ),
                    ("Rétabli", instant(&incident["ended_at"], 'f')),
                    ("Temps de réponse", number(&payload["check"]["latency_ms"], " ms")),
                    (
                        "Visites perdues (estimation)",
                        number(&payload["impact"]["lost_visits"], ""),
                    ),
                    (
                        "Erreurs 5xx Cloudflare",
                        number(&payload["cloudflare"]["errors_5xx"], ""),
                    ),
                ],
            }
        }
        "monitor.slow" => Embed {
            color: ORANGE,
            title: format!("🟠 {name} répond lentement"),
            description: format!(
                "Le service reste disponible, mais il dépasse le seuil depuis {SLOW_CHECKS_TO_CHANGE} vérifications de suite."
            ),
            fields: response_time(payload, target),
        },
        "monitor.slow_recovered" => Embed {
            color: GREEN,
            title: format!("🟢 {name} : temps de réponse revenu à la normale"),
            description: String::new(),
            fields: response_time(payload, target),
        },
        "certificate.expiring" => {
            let certificate = &payload["certificate"];

            Embed {
                color: AMBER,
                title: format!(
                    "🟡 Certificat de {name} : expire dans {}",
                    days(certificate["days_left"].as_i64().unwrap_or_default())
                ),
                description: "Renouvelez-le avant cette date pour éviter une alerte de sécurité chez vos visiteurs."
                    .to_owned(),
                fields: vec![
                    ("Cible", target),
                    ("Expiration", instant(&certificate["expires_at"], 'D')),
                ],
            }
        }
        "domain.expiring" => {
            let domain = &payload["domain"];
            let name_of_domain = domain["name"].as_str().unwrap_or(name);
            let days_left = domain["days_left"].as_i64().unwrap_or_default();
            let (color, title) = if days_left < 0 {
                (RED, format!("🔴 Domaine {name_of_domain} : expiré"))
            } else {
                (
                    AMBER,
                    format!("🟡 Domaine {name_of_domain} : expire dans {}", days(days_left)),
                )
            };

            Embed {
                color,
                title,
                description: "Date annoncée par le registre du nom de domaine.".to_owned(),
                fields: vec![
                    ("Moniteur", Some(name.to_owned())),
                    ("Expiration", instant(&domain["expires_at"], 'D')),
                ],
            }
        }
        "integration.disconnected" => Embed {
            color: RED,
            title: format!(
                "🔴 Connexion Cloudflare à refaire : {}",
                payload["site"]["name"].as_str().unwrap_or("site")
            ),
            description: lines(payload).join("\n"),
            fields: vec![("Site", payload["site"]["domain"].as_str().map(str::to_owned))],
        },
        event @ ("site.tracking_missing" | "site.tracking_restored" | "site.errors" | "site.errors_resolved") => {
            let (color, emoji) = match event {
                "site.tracking_missing" => (ORANGE, "🟠"),
                "site.errors" => (RED, "🔴"),
                _ => (GREEN, "🟢"),
            };

            Embed {
                color,
                title: format!("{emoji} {}", site_title(payload)),
                description: lines(payload).join("\n"),
                fields: vec![("Site", payload["site"]["domain"].as_str().map(str::to_owned))],
            }
        }
        "channel.test" => Embed {
            color: VIOLET,
            title: "✅ Le canal fonctionne".to_owned(),
            description: lines(payload).join("\n"),
            fields: Vec::new(),
        },
        _ => Embed {
            color: VIOLET,
            title: payload["title"]
                .as_str()
                .map(|title| title.trim_start_matches("Pulsamet - "))
                .unwrap_or("Pulsamet")
                .to_owned(),
            description: lines(payload).join("\n"),
            fields: Vec::new(),
        },
    };

    message(embed, payload["url"].as_str(), payload["occurred_at"].as_str())
}

/// Corps du webhook Discord pour le rapport hebdomadaire : un embed de synthèse puis un par site,
/// dans les limites de Discord (10 embeds, 6000 caractères au total).
pub fn digest(digest: &Digest, sent_at: Timestamp) -> Value {
    let at = sent_at.to_string();
    let mut embeds: Vec<Value> = digest
        .sites
        .iter()
        .map(site_embed)
        .chain((!digest.others.is_empty()).then(|| {
            embed_value(
                Embed {
                    color: week_color(&digest.others),
                    title: "Autres moniteurs".to_owned(),
                    description: weeks(&digest.others, SITE_DESCRIPTION_LIMIT),
                    fields: Vec::new(),
                },
                None,
                None,
            )
        }))
        .collect();

    let upcoming = (!digest.upcoming.is_empty()).then(|| {
        digest
            .upcoming
            .iter()
            .map(|entry| format!("- {entry}"))
            .collect::<Vec<_>>()
            .join("\n")
    });
    let summary = |hidden: usize| {
        let mut description = digest.headline.clone();
        if hidden > 0 {
            description.push_str(&format!("\n\n… et {hidden} autres sites dans Pulsamet."));
        }

        embed_value(
            Embed {
                color: if digest.incidents() == 0 { GREEN } else { ORANGE },
                title: format!("Rapport hebdomadaire {}", digest.period),
                description,
                fields: vec![("À renouveler dans les 30 prochains jours", upcoming.clone())],
            },
            Some(&digest.url),
            Some(&at),
        )
    };

    let mut used = embed_size(&summary(embeds.len()));
    let mut kept = 0;
    for embed in &embeds {
        let size = embed_size(embed);
        if kept == MAX_EMBEDS - 1 || used + size > MESSAGE_LIMIT {
            break;
        }
        used += size;
        kept += 1;
    }
    let hidden = embeds.len() - kept;
    embeds.truncate(kept);
    embeds.insert(0, summary(hidden));

    json!({ "embeds": embeds })
}

fn site_embed(site: &SiteReport) -> Value {
    let mut description = weeks(&site.monitors, SITE_DESCRIPTION_LIMIT);
    if let Some(lost) = site.lost_visits {
        description.push_str(&format!("\n{}", digest::lost_visits_line(lost)));
    }
    let visits = site.visits.as_ref().map(|visits| {
        [
            Some(visits.summary()),
            visits.pages_line().map(|pages| format!("Pages : {pages}")),
            visits.source_line().map(|source| format!("Source : {source}")),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n")
    });

    embed_value(
        Embed {
            color: week_color(&site.monitors),
            title: format!("{} ({})", site.name, site.domain),
            description,
            fields: vec![
                ("Visites", visits),
                ("Cloudflare", site.cloudflare.as_ref().and_then(CloudflareWeek::summary)),
            ],
        },
        None,
        None,
    )
}

fn week_color(weeks: &[Week]) -> u32 {
    if weeks.iter().any(|week| week.incidents > 0) {
        ORANGE
    } else {
        GREEN
    }
}

fn embed_value(embed: Embed, url: Option<&str>, at: Option<&str>) -> Value {
    message(embed, url, at)["embeds"][0].take()
}

/// Caractères comptés par Discord dans la limite globale d'un message.
fn embed_size(embed: &Value) -> usize {
    let text = |value: &Value| value.as_str().map_or(0, |text| text.chars().count());
    let fields: usize = embed["fields"]
        .as_array()
        .map(|fields| {
            fields
                .iter()
                .map(|field| text(&field["name"]) + text(&field["value"]))
                .sum()
        })
        .unwrap_or_default();

    text(&embed["title"]) + text(&embed["description"]) + text(&embed["footer"]["text"]) + fields
}

/// Une ligne par moniteur, dans la limite de taille donnée.
fn weeks(weeks: &[Week], limit: usize) -> String {
    let mut description = String::new();

    for (index, week) in weeks.iter().enumerate() {
        let line = week_line(week);
        let rest = weeks.len() - index;
        let footer = format!("\n… et {rest} autres moniteurs dans Pulsamet.");
        if description.chars().count() + line.chars().count() + footer.chars().count() + 1 > limit {
            description.push_str(&footer);
            break;
        }
        if !description.is_empty() {
            description.push('\n');
        }
        description.push_str(&line);
    }

    description
}

fn week_line(week: &Week) -> String {
    let mut parts = vec![week.availability.map_or_else(
        || "disponibilité inconnue".to_owned(),
        |value| format!("{} %", digest::percent(value)),
    )];
    if let Some(latency) = week.latency_ms {
        parts.push(format!("{latency:.0} ms"));
    }
    if week.incidents > 0 {
        parts.push(format!(
            "{} {} ({})",
            week.incidents,
            if week.incidents > 1 { "incidents" } else { "incident" },
            digest::duration(week.downtime_ms)
        ));
    }

    format!(
        "{} **{}** : {}",
        if week.incidents > 0 { "🔴" } else { "🟢" },
        week.name,
        parts.join(" - ")
    )
}

fn message(embed: Embed, url: Option<&str>, at: Option<&str>) -> Value {
    let mut body = Map::new();
    body.insert("title".to_owned(), json!(truncate(&embed.title, TITLE_LIMIT)));
    body.insert("color".to_owned(), json!(embed.color));
    if !embed.description.is_empty() {
        body.insert(
            "description".to_owned(),
            json!(truncate(&embed.description, DESCRIPTION_LIMIT)),
        );
    }
    if let Some(url) = url {
        body.insert("url".to_owned(), json!(url));
    }
    let fields: Vec<Value> = embed
        .fields
        .into_iter()
        .filter_map(|(name, value)| {
            let value = value.filter(|value| !value.is_empty())?;
            let inline = value.chars().count() <= 40;

            Some(json!({ "name": name, "value": truncate(&value, FIELD_LIMIT), "inline": inline }))
        })
        .collect();
    if !fields.is_empty() {
        body.insert("fields".to_owned(), json!(fields));
    }
    body.insert("footer".to_owned(), json!({ "text": "Pulsamet" }));
    if let Some(at) = at {
        body.insert("timestamp".to_owned(), json!(at));
    }

    json!({ "embeds": [body] })
}

fn response_time(payload: &Value, target: Option<String>) -> Vec<(&'static str, Option<String>)> {
    let response_time = &payload["response_time"];

    vec![
        ("Cible", target),
        ("Temps de réponse", number(&response_time["latency_ms"], " ms")),
        ("Seuil", number(&response_time["threshold_ms"], " ms")),
    ]
}

fn site_title(payload: &Value) -> &str {
    payload["title"]
        .as_str()
        .map(|title| title.trim_start_matches("Pulsamet - "))
        .unwrap_or("Pulsamet")
}

fn instant(value: &Value, format: char) -> Option<String> {
    let at: Timestamp = value.as_str()?.parse().ok()?;

    Some(format!("<t:{}:{format}>", at.as_second()))
}

fn number(value: &Value, unit: &str) -> Option<String> {
    value.as_i64().map(|number| format!("{number}{unit}"))
}

fn days(count: i64) -> String {
    format!("{count} {}", if count > 1 { "jours" } else { "jour" })
}

fn lines(payload: &Value) -> Vec<&str> {
    payload["lines"]
        .as_array()
        .map(|lines| lines.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

fn truncate(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_digest_stays_within_the_description_limit() {
        let monitors: Vec<Week> = (0..400)
            .map(|index| Week {
                name: format!("Moniteur numéro {index}"),
                availability: Some(99.5),
                latency_ms: Some(120.0),
                incidents: 0,
                downtime_ms: 0,
            })
            .collect();

        let description = weeks(&monitors, DESCRIPTION_LIMIT);

        assert!(description.chars().count() <= DESCRIPTION_LIMIT);
        assert!(description.ends_with("autres moniteurs dans Pulsamet."));
        assert!(description.contains("**Moniteur numéro 0**"));
    }
}
