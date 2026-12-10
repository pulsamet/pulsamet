use std::collections::HashSet;

use laravel::db;
use serde::Serialize;

use crate::models::{Monitor, MonitorType, Site, SiteIntegration};

const RECENT_EVENT_SECONDS: i64 = 7 * 86_400;

#[derive(Serialize)]
pub struct Item {
    key: &'static str,
    label: &'static str,
    done: bool,
    href: String,
    action: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checklist {
    items: Vec<Item>,
    done: usize,
    total: usize,
    cloudflare_monitors: Vec<String>,
}

impl Checklist {
    pub fn done(&self) -> usize {
        self.done
    }

    pub fn total(&self) -> usize {
        self.total
    }
}

pub async fn for_sites(sites: &[&Site]) -> laravel::Result<Vec<Checklist>> {
    if sites.is_empty() {
        return Ok(Vec::new());
    }

    let ids: Vec<i64> = sites.iter().map(|site| site.id).collect();
    let monitors = Monitor::query()
        .filter(Monitor::site_id.is_in(ids.clone()))
        .filter(Monitor::enabled.eq(true))
        .get()
        .await?;
    let with_cloudflare: HashSet<i64> = SiteIntegration::query()
        .filter(SiteIntegration::site_id.is_in(ids.clone()))
        .pluck(SiteIntegration::site_id)
        .await?
        .into_iter()
        .collect();
    let with_alerts: HashSet<i64> = db::query!(
        "SELECT DISTINCT m.site_id FROM monitors m
        JOIN monitor_channels mc ON mc.monitor_id = m.id
        JOIN monitor_notification_channels c ON c.id = mc.channel_id
        WHERE m.enabled AND c.enabled AND m.site_id IN ({...ids})"
    )
    .select_as::<i64>()
    .await?
    .into_iter()
    .collect();

    let now = crate::monitoring::now().as_second();

    Ok(sites
        .iter()
        .map(|site| {
            let own: Vec<&Monitor> = monitors
                .iter()
                .filter(|monitor| monitor.site_id == Some(site.id))
                .collect();

            build(
                site,
                &own,
                now,
                with_alerts.contains(&site.id),
                with_cloudflare.contains(&site.id),
            )
        })
        .collect())
}

fn build(site: &Site, monitors: &[&Monitor], now: i64, has_alerts: bool, has_cloudflare: bool) -> Checklist {
    let availability = monitors.iter().filter(|monitor| monitor.kind == MonitorType::Http);
    let cloudflare_monitors: Vec<String> = monitors
        .iter()
        .filter(|monitor| monitor.behind_cloudflare)
        .map(|monitor| monitor.name.clone())
        .collect();

    let receives_visits = site
        .last_event_at
        .is_some_and(|at| now - at.as_second() <= RECENT_EVENT_SECONDS);
    let new_monitor = format!("/monitors/create?site={}", site.id);

    let mut items = vec![
        Item {
            key: "script",
            label: "Le script reçoit des visites",
            done: receives_visits,
            href: "#installation".into(),
            action: "Voir l'installation",
        },
        Item {
            key: "monitor",
            label: "Un moniteur surveille la disponibilité",
            done: availability.clone().next().is_some(),
            href: new_monitor.clone(),
            action: "Créer un moniteur",
        },
        Item {
            key: "certificate",
            label: "Le certificat SSL est surveillé",
            done: availability.clone().any(|monitor| monitor.is_https()),
            href: new_monitor.clone(),
            action: "Créer un moniteur HTTPS",
        },
        Item {
            key: "domain",
            label: "Le nom de domaine est surveillé",
            done: availability.clone().any(|monitor| monitor.domain_check_enabled),
            href: new_monitor,
            action: "Créer un moniteur",
        },
        Item {
            key: "alerts",
            label: "Les alertes sont envoyées quelque part",
            done: has_alerts,
            href: "/monitor-channels".into(),
            action: "Configurer les canaux",
        },
    ];

    if has_cloudflare || !cloudflare_monitors.is_empty() {
        items.push(Item {
            key: "cloudflare",
            label: "Cloudflare est connecté",
            done: has_cloudflare,
            href: "#cloudflare".into(),
            action: "Connecter Cloudflare",
        });
    }

    Checklist {
        done: items.iter().filter(|item| item.done).count(),
        total: items.len(),
        items,
        cloudflare_monitors,
    }
}
