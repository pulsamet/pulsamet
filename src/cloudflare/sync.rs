//! Synchronisation des métriques Cloudflare.
//!
//! Chaque intégration due est réservée par un bail (`FOR UPDATE SKIP LOCKED`), comme les travaux
//! du monitoring. Deux datasets (`http` et `security`) avancent chacun à leur rythme : un point de
//! reprise (`covered_until`) ne bouge qu'après l'écriture réussie de sa fenêtre, et un dataset en
//! erreur ne bloque pas l'autre. Toute écriture vérifie que la génération n'a pas changé : un token
//! remplacé, une déconnexion ou un effacement pendant la synchronisation n'écrivent plus rien.

use laravel::db::{self, Json};
use laravel::model::update;
use laravel::prelude::*;
use laravel::time::Timestamp;
use pulsamet_cloudflare::{
    Alias, Capabilities, Dataset, Failure, HostScope, MetricRow, SecurityMode, Window, floor_to, http_request,
    insert_metrics, parse_http, parse_security, security_request,
};

use crate::cloudflare::api;
use crate::models::{DatasetState, IntegrationDatasets, IntegrationStatus, Site, SiteIntegration};
use crate::monitoring::{notifications, now as current_time};
use crate::services::clickhouse::Clickhouse;

const LEASE_SECONDS: i64 = 300;
const MAX_PER_RUN: i64 = 4;
const SYNC_INTERVAL_SECONDS: i64 = 300;
const CATCH_UP_INTERVAL_SECONDS: i64 = 60;
const BACKFILL_INTERVAL_SECONDS: i64 = 120;
const MAX_BACKOFF_SECONDS: i64 = 1800;
/// Cloudflare complète ses données avec retard : on relit les dernières minutes à chaque passage.
const OVERLAP_SECONDS: i64 = 900;
const SAFETY_MARGIN_SECONDS: i64 = 300;
const FIRST_IMPORT_SECONDS: i64 = 24 * 3600;
const MAX_LIVE_WINDOW_SECONDS: i64 = 6 * 3600;
const RAW_WINDOW_SECONDS: i64 = 3600;
const RAW_MIN_WINDOW_SECONDS: i64 = 300;
const BACKFILL_DAYS: i64 = 30;
const BACKFILL_WINDOW_SECONDS: i64 = 3600;
const BACKFILL_WINDOWS_PER_RUN: usize = 6;
/// Requêtes GraphQL au plus par intégration et par passage, pour ménager le quota de 300 par 5 minutes.
const REQUESTS_PER_RUN: u32 = 12;

const NODE_SECURITY: &str = "security";
const NODE_SECURITY_RAW: &str = "security_raw";

/// Réserve les intégrations dues et les synchronise. Renvoie leur nombre.
pub async fn sync_due(clickhouse: &Clickhouse, retention_days: u32) -> laravel::Result<usize> {
    let claimed = claim(MAX_PER_RUN, current_time()).await?;
    let count = claimed.len();

    for integration in claimed {
        let id = integration.id;
        if let Err(error) = sync(integration, clickhouse, retention_days).await {
            tracing::error!(%error, integration = id, "cloudflare synchronisation failed");
        }
    }

    Ok(count)
}

/// Rend l'intégration d'un site due tout de suite. `false` si elle n'est pas synchronisable.
pub async fn request_sync(site_id: i64) -> laravel::Result<bool> {
    let now = current_time();
    let updated = db::query!(
        "UPDATE site_integrations SET next_sync_at = {now}, updated_at = {now}
        WHERE site_id = {site_id} AND provider = 'cloudflare' AND credentials IS NOT NULL
            AND status IN ('synchronisation', 'actif')"
    )
    .update()
    .await?;

    Ok(updated > 0)
}

pub async fn claim(limit: i64, now: Timestamp) -> laravel::Result<Vec<SiteIntegration>> {
    let lease_until = now + LEASE_SECONDS.seconds();
    let ids = db::query!(
        "UPDATE site_integrations SET lease_until = {lease_until}, updated_at = {now}
        WHERE id IN (
            SELECT id FROM site_integrations
            WHERE provider = 'cloudflare' AND credentials IS NOT NULL
                AND status IN ('synchronisation', 'actif')
                AND next_sync_at <= {now} AND (lease_until IS NULL OR lease_until < {now})
            ORDER BY next_sync_at
            LIMIT {limit}
            FOR UPDATE SKIP LOCKED
        )
        RETURNING id"
    )
    .update_returning_all_as::<i64>()
    .await?;

    if ids.is_empty() {
        return Ok(Vec::new());
    }

    SiteIntegration::query()
        .filter(SiteIntegration::id.is_in(ids))
        .order_by(SiteIntegration::next_sync_at)
        .get()
        .await
}

/// Supprime les métriques au-delà de la rétention, la même que les événements Analytics.
pub async fn purge_expired(clickhouse: &Clickhouse, retention_days: u32) -> laravel::Result<()> {
    if retention_days == 0 {
        return Ok(());
    }

    let cutoff = current_time().as_second() - i64::from(retention_days) * 86_400;
    pulsamet_cloudflare::delete_metrics_before(clickhouse.client(), cutoff).await?;

    Ok(())
}

pub async fn sync(integration: SiteIntegration, clickhouse: &Clickhouse, retention_days: u32) -> laravel::Result<()> {
    let Some(token) = integration
        .credentials
        .as_ref()
        .map(|token| AsRef::<str>::as_ref(token).to_owned())
    else {
        return Ok(());
    };
    let Some(site) = Site::find(integration.site_id).await? else {
        return Ok(());
    };

    let config = &integration.config;
    let scope = HostScope::new(&config.zone_name, &site.allowed_hosts().await?, &config.excluded_hosts);
    let mut run = Run {
        clickhouse,
        id: integration.id,
        site_id: integration.site_id,
        generation: integration.generation,
        token,
        zone_id: config.zone_id.clone(),
        scope,
        capabilities: integration
            .capabilities
            .as_ref()
            .map(|capabilities| capabilities.0.clone())
            .unwrap_or_default(),
        datasets: integration.datasets.0.clone(),
        now: current_time().as_second(),
        budget: REQUESTS_PER_RUN,
        horizon_days: match retention_days {
            0 => BACKFILL_DAYS,
            days => BACKFILL_DAYS.min(i64::from(days)),
        },
        outcome: Outcome::default(),
    };

    run.execute().await?;
    let reconnect = run.finish().await?;

    if let Some(integration) = reconnect {
        notifications::integration_disconnected(&site, &integration).await?;
    }

    Ok(())
}

struct Run<'a> {
    clickhouse: &'a Clickhouse,
    id: i64,
    site_id: i64,
    generation: i32,
    token: String,
    zone_id: String,
    scope: HostScope,
    capabilities: Capabilities,
    datasets: IntegrationDatasets,
    now: i64,
    budget: u32,
    horizon_days: i64,
    outcome: Outcome,
}

#[derive(Default)]
struct Outcome {
    progressed: bool,
    failed: bool,
    unauthorized: bool,
    rate_limited_seconds: Option<u64>,
    more_live: bool,
    more_backfill: bool,
    superseded: bool,
}

/// Pourquoi un dataset s'arrête avant la fin de son travail.
enum Halt {
    Failed(Failure),
    /// Le quota de requêtes du passage est épuisé : on reprend au prochain.
    Budget,
    /// La génération a changé : plus rien ne doit être écrit.
    Superseded,
    Internal(laravel::Error),
}

impl From<laravel::Error> for Halt {
    fn from(error: laravel::Error) -> Self {
        Self::Internal(error)
    }
}

type Flow<T> = Result<T, Halt>;

/// Découpage d'un dataset : taille de ses créneaux, fenêtre maximale d'une requête, historique lisible.
#[derive(Clone, Copy)]
struct Plan {
    bucket: i64,
    chunk: i64,
    history: i64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Live,
    Backfill,
}

impl Run<'_> {
    async fn execute(&mut self) -> laravel::Result<()> {
        if self.scope.is_empty() {
            self.fail(
                Dataset::Http,
                Failure::Invalid("Aucun domaine du site n'appartient plus à la zone.".to_owned()),
            );
            return Ok(());
        }

        for dataset in [Dataset::Http, Dataset::Security] {
            if self.outcome.unauthorized || self.outcome.rate_limited_seconds.is_some() || self.outcome.superseded {
                break;
            }
            match self.step(dataset).await {
                Ok(()) => self.succeed(dataset),
                Err(Halt::Budget) => {}
                Err(Halt::Superseded) => self.outcome.superseded = true,
                Err(Halt::Failed(failure)) => self.fail(dataset, failure),
                Err(Halt::Internal(error)) => return Err(error),
            }
        }

        Ok(())
    }

    fn succeed(&mut self, dataset: Dataset) {
        let state = self.state_mut(dataset);
        state.failures = 0;
        state.last_error = None;
    }

    fn fail(&mut self, dataset: Dataset, failure: Failure) {
        let message = failure.message();
        let state = self.state_mut(dataset);
        state.failures += 1;
        state.last_error = Some(message);

        self.outcome.failed = true;
        match failure {
            Failure::Unauthorized => self.outcome.unauthorized = true,
            Failure::RateLimited { retry_after_seconds } => {
                let current = self.outcome.rate_limited_seconds.unwrap_or(0);
                self.outcome.rate_limited_seconds = Some(current.max(retry_after_seconds));
            }
            _ => {}
        }
    }

    fn state(&self, dataset: Dataset) -> &DatasetState {
        match dataset {
            Dataset::Http => &self.datasets.http,
            Dataset::Security => &self.datasets.security,
        }
    }

    fn state_mut(&mut self, dataset: Dataset) -> &mut DatasetState {
        match dataset {
            Dataset::Http => &mut self.datasets.http,
            Dataset::Security => &mut self.datasets.security,
        }
    }

    /// Capacités vues par ce passage : un nœud refusé par la zone est écarté sans attendre un nouveau test.
    fn effective_capabilities(&self) -> Capabilities {
        let mut capabilities = self.capabilities.clone();
        let security = &self.datasets.security.unavailable;
        if security.iter().any(|node| node == NODE_SECURITY) {
            capabilities.firewall_groups = None;
        }
        if security.iter().any(|node| node == NODE_SECURITY_RAW) {
            capabilities.firewall_groups = None;
            capabilities.firewall_events = None;
        }

        capabilities
    }

    fn plan(&self, dataset: Dataset) -> Option<Plan> {
        let capabilities = self.effective_capabilities();
        let (bucket, chunk, settings) = match dataset {
            Dataset::Http => {
                let (settings, time) = capabilities.http()?;
                (time.seconds(), MAX_LIVE_WINDOW_SECONDS, settings.clone())
            }
            Dataset::Security => match capabilities.security() {
                SecurityMode::Groups(time) => (time.seconds(), MAX_LIVE_WINDOW_SECONDS, capabilities.firewall_groups?),
                SecurityMode::Raw => (
                    RAW_MIN_WINDOW_SECONDS,
                    RAW_WINDOW_SECONDS,
                    capabilities.firewall_events?,
                ),
                SecurityMode::Unavailable => return None,
            },
        };
        let chunk = if settings.max_duration > 0 {
            chunk.min(settings.max_duration)
        } else {
            chunk
        };

        Some(Plan {
            bucket,
            chunk: floor_to(chunk, bucket).max(bucket),
            history: settings.not_older_than,
        })
    }

    async fn step(&mut self, dataset: Dataset) -> Flow<()> {
        // Un refus de la zone change le plan (groupes puis événements bruts) : on le recalcule.
        for _ in 0..3 {
            let Some(plan) = self.plan(dataset) else {
                return Ok(());
            };

            match self.run_plan(dataset, plan).await? {
                Applied::Done => return Ok(()),
                Applied::Replan => continue,
            }
        }

        Ok(())
    }

    async fn run_plan(&mut self, dataset: Dataset, plan: Plan) -> Flow<Applied> {
        while let Some(window) = live_window(self.state(dataset), plan, self.now) {
            let before = self.state(dataset).covered_until;
            if self.apply_window(dataset, window, Direction::Live).await? == Applied::Replan {
                return Ok(Applied::Replan);
            }
            self.outcome.progressed = true;
            // Une fenêtre plus courte que le recouvrement n'avance pas : on reprend au prochain passage.
            if self.state(dataset).covered_until == before {
                self.outcome.more_live = true;
                break;
            }
        }

        for _ in 0..BACKFILL_WINDOWS_PER_RUN {
            let Some(window) = backfill_window(self.state(dataset), plan, self.now, self.horizon_days) else {
                break;
            };
            if self.apply_window(dataset, window, Direction::Backfill).await? == Applied::Replan {
                return Ok(Applied::Replan);
            }
            self.outcome.progressed = true;
        }
        if backfill_window(self.state(dataset), plan, self.now, self.horizon_days).is_some() {
            self.outcome.more_backfill = true;
        }

        Ok(Applied::Done)
    }

    async fn apply_window(&mut self, dataset: Dataset, window: Window, direction: Direction) -> Flow<Applied> {
        let applied = match dataset {
            Dataset::Http => self.apply_http(window).await,
            Dataset::Security => self.apply_security(window).await,
        };
        match &applied {
            Err(Halt::Budget) if direction == Direction::Live => self.outcome.more_live = true,
            Err(Halt::Budget) => self.outcome.more_backfill = true,
            _ => {}
        }
        if applied? == Applied::Replan {
            return Ok(Applied::Replan);
        }

        let state = self.state_mut(dataset);
        match direction {
            Direction::Live => {
                if state.covered_until.is_none() {
                    state.backfilled_from = Some(window.start);
                }
                state.covered_until = Some(state.covered_until.unwrap_or(window.end).max(window.end));
            }
            Direction::Backfill => state.backfilled_from = Some(window.start),
        }

        Ok(Applied::Done)
    }

    async fn apply_http(&mut self, window: Window) -> Flow<Applied> {
        let skip: Vec<Alias> = self
            .datasets
            .http
            .unavailable
            .iter()
            .filter_map(|node| Alias::from_name(node))
            .collect();
        let Some(query) = http_request(&self.zone_id, &self.capabilities, &self.scope, window, &skip) else {
            return Ok(Applied::Done);
        };

        let body = self.send(&query.request).await?;
        let parsed = parse_http(&body, &query.aliases, query.time);
        self.write(&parsed.rows).await?;

        let mut blocking = None;
        for (alias, failure) in parsed.failed {
            match failure {
                Failure::NoAccess => self.datasets.http.unavailable.push(alias.name().to_owned()),
                failure => blocking = Some(failure),
            }
        }

        match blocking {
            Some(failure) => Err(Halt::Failed(failure)),
            None => Ok(Applied::Done),
        }
    }

    async fn apply_security(&mut self, window: Window) -> Flow<Applied> {
        let capabilities = self.effective_capabilities();
        let Some(first) = security_request(&self.zone_id, &capabilities, &self.scope, window) else {
            return Ok(Applied::Done);
        };

        let mut rows: Vec<MetricRow> = Vec::new();
        let mut pending = vec![(window, first)];
        while let Some((window, query)) = pending.pop() {
            let body = self.send(&query.request).await?;
            let result = parse_security(&body, query.mode, query.limit);

            if let Some(failure) = result.parsed.failure(Alias::Security).cloned() {
                if failure != Failure::NoAccess {
                    return Err(Halt::Failed(failure));
                }
                let node = if query.mode == SecurityMode::Raw {
                    NODE_SECURITY_RAW
                } else {
                    NODE_SECURITY
                };
                self.datasets.security.unavailable.push(node.to_owned());

                return Ok(Applied::Replan);
            }

            // Page pleine en événements bruts : on relit en fenêtres plus courtes pour ne rien manquer.
            if result.truncated && window.seconds() > RAW_MIN_WINDOW_SECONDS {
                let middle = floor_to(window.start + window.seconds() / 2, RAW_MIN_WINDOW_SECONDS)
                    .max(window.start + RAW_MIN_WINDOW_SECONDS);
                for half in [
                    Window {
                        start: window.start,
                        end: middle,
                    },
                    Window {
                        start: middle,
                        end: window.end,
                    },
                ] {
                    if half.end > half.start
                        && let Some(query) = security_request(&self.zone_id, &capabilities, &self.scope, half)
                    {
                        pending.push((half, query));
                    }
                }
                continue;
            }
            rows.extend(result.parsed.rows);
        }

        self.write(&rows).await?;

        Ok(Applied::Done)
    }

    async fn send(&mut self, request: &pulsamet_cloudflare::Request) -> Flow<serde_json::Value> {
        if self.budget == 0 {
            return Err(Halt::Budget);
        }
        self.budget -= 1;

        api::graphql(&self.token, request).await.map_err(Halt::Failed)
    }

    async fn write(&self, rows: &[MetricRow]) -> Flow<()> {
        if rows.is_empty() {
            return Ok(());
        }
        let current = SiteIntegration::query()
            .filter(SiteIntegration::id.eq(self.id) & SiteIntegration::generation.eq(self.generation))
            .exists()
            .await?;
        if !current {
            return Err(Halt::Superseded);
        }

        let version = u64::try_from(laravel::now().timestamp().as_millisecond()).unwrap_or_default();
        insert_metrics(self.clickhouse.client(), self.site_id as u64, version, rows)
            .await
            .map_err(|error| {
                tracing::error!(%error, site = self.site_id, "cloudflare metrics write failed");
                Halt::Failed(Failure::Invalid("Écriture des métriques impossible.".to_owned()))
            })
    }

    /// Enregistre l'état du passage. Renvoie l'intégration quand elle vient de passer à « à reconnecter » :
    /// c'est le seul cas où une alerte part, une fois par passage à cet état.
    async fn finish(self) -> laravel::Result<Option<SiteIntegration>> {
        if self.outcome.superseded {
            return Ok(None);
        }

        let now = Timestamp::from_second(self.now)?;
        let outcome = &self.outcome;
        let failures = self.datasets.http.failures.max(self.datasets.security.failures);
        let next_sync_at = if outcome.unauthorized {
            None
        } else {
            let wait = if let Some(seconds) = outcome.rate_limited_seconds {
                i64::try_from(seconds).unwrap_or(SYNC_INTERVAL_SECONDS)
            } else if outcome.failed {
                backoff_seconds(failures)
            } else if outcome.more_live {
                CATCH_UP_INTERVAL_SECONDS
            } else if outcome.more_backfill {
                BACKFILL_INTERVAL_SECONDS
            } else {
                // Décalage stable par intégration pour étaler les appels.
                SYNC_INTERVAL_SECONDS + self.id.rem_euclid(30)
            };
            Some(now + wait.seconds())
        };
        let succeeded = outcome.progressed || !outcome.failed;
        let unauthorized = outcome.unauthorized;

        let (id, generation) = (self.id, self.generation);
        let datasets = Json(self.datasets);
        let (hostnames, ignored_hosts) = (self.scope.covered().to_vec(), self.scope.ignored().to_vec());

        db::transaction(async |_| {
            let Some(mut integration) = SiteIntegration::query()
                .filter(SiteIntegration::id.eq(id) & SiteIntegration::generation.eq(generation))
                .lock_for_update()
                .first()
                .await?
            else {
                return Ok(None);
            };

            let previous = integration.status;
            let last_success_at = if succeeded {
                Some(now)
            } else {
                integration.last_success_at
            };
            let status = if unauthorized {
                IntegrationStatus::NeedsReconnect
            } else if last_success_at.is_some() {
                IntegrationStatus::Active
            } else {
                IntegrationStatus::Syncing
            };
            let mut config = integration.config.0.clone();
            config.hostnames = hostnames;
            config.ignored_hosts = ignored_hosts;
            update!(integration {
                datasets,
                config: Json(config),
                status,
                last_success_at,
                next_sync_at,
                lease_until: None::<Timestamp>,
            })
            .await?;

            Ok((unauthorized && previous != IntegrationStatus::NeedsReconnect).then_some(integration))
        })
        .await
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Applied {
    Done,
    Replan,
}

/// 1, 2, 4… minutes, plafonné à 30 minutes.
fn backoff_seconds(failures: u32) -> i64 {
    (60_i64 << failures.saturating_sub(1).min(10)).min(MAX_BACKOFF_SECONDS)
}

/// Prochaine fenêtre à lire vers le présent : depuis le point de reprise moins le recouvrement,
/// ou 24 heures en arrière au premier import. `None` quand tout est lu.
fn live_window(state: &DatasetState, plan: Plan, now: i64) -> Option<Window> {
    let limit = floor_to(now - SAFETY_MARGIN_SECONDS, plan.bucket);
    if state.covered_until.is_some_and(|covered| covered >= limit) {
        return None;
    }

    let mut start = match state.covered_until {
        Some(covered) => floor_to(covered - OVERLAP_SECONDS, plan.bucket),
        // Aligné sur l'heure : le rattrapage et les créneaux horaires des pays ne se chevauchent pas à moitié.
        None => floor_to(limit - FIRST_IMPORT_SECONDS, 3600),
    };
    if plan.history > 0 {
        start = start.max(ceil_to(now - plan.history + 3600, 3600));
    }
    let end = (start + plan.chunk).min(limit);

    (end > start).then_some(Window { start, end })
}

/// Fenêtre d'une heure juste avant la période déjà rattrapée, tant que l'historique le permet.
fn backfill_window(state: &DatasetState, plan: Plan, now: i64, horizon_days: i64) -> Option<Window> {
    let from = state.backfilled_from?;
    let mut oldest = now - horizon_days * 86_400;
    if plan.history > 0 {
        oldest = oldest.max(now - plan.history + 3600);
    }
    let target = ceil_to(oldest, 3600);
    if from <= target {
        return None;
    }

    Some(Window {
        start: target.max(from - BACKFILL_WINDOW_SECONDS),
        end: from,
    })
}

fn ceil_to(seconds: i64, step: i64) -> i64 {
    floor_to(seconds + step - 1, step)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_001_000;

    fn plan() -> Plan {
        Plan {
            bucket: 300,
            chunk: MAX_LIVE_WINDOW_SECONDS,
            history: 31 * 86_400,
        }
    }

    #[test]
    fn the_first_import_covers_the_last_day_from_a_full_hour() {
        let window = live_window(&DatasetState::default(), plan(), NOW).unwrap();

        assert_eq!(window.start % 3600, 0);
        assert!(window.start <= floor_to(NOW - SAFETY_MARGIN_SECONDS, 300) - FIRST_IMPORT_SECONDS);
        assert_eq!(window.end - window.start, MAX_LIVE_WINDOW_SECONDS);
    }

    #[test]
    fn a_live_window_rereads_the_last_fifteen_minutes() {
        let state = DatasetState {
            covered_until: Some(1_799_999_700),
            ..DatasetState::default()
        };

        let window = live_window(&state, plan(), NOW).unwrap();

        assert_eq!(window.start, 1_799_999_700 - OVERLAP_SECONDS);
        assert_eq!(window.end, floor_to(NOW - SAFETY_MARGIN_SECONDS, 300));
    }

    #[test]
    fn nothing_is_read_once_caught_up() {
        let state = DatasetState {
            covered_until: Some(floor_to(NOW - SAFETY_MARGIN_SECONDS, 300)),
            ..DatasetState::default()
        };

        assert!(live_window(&state, plan(), NOW).is_none());
    }

    #[test]
    fn backfill_walks_back_one_hour_at_a_time_up_to_the_horizon() {
        let state = DatasetState {
            backfilled_from: Some(1_799_986_400),
            ..DatasetState::default()
        };

        let window = backfill_window(&state, plan(), NOW, 30).unwrap();
        assert_eq!(window.end - window.start, 3600);
        assert_eq!(window.end, 1_799_986_400);

        let exhausted = DatasetState {
            backfilled_from: Some(ceil_to(NOW - 30 * 86_400, 3600)),
            ..DatasetState::default()
        };
        assert!(backfill_window(&exhausted, plan(), NOW, 30).is_none());
    }

    #[test]
    fn backfill_respects_the_history_cloudflare_keeps() {
        let short = Plan {
            history: 2 * 86_400,
            ..plan()
        };
        let state = DatasetState {
            backfilled_from: Some(ceil_to(NOW - 86_400, 3600)),
            ..DatasetState::default()
        };

        let window = backfill_window(&state, short, NOW, 30).unwrap();

        assert!(window.start >= NOW - 2 * 86_400 + 3600 - 3600);
    }

    #[test]
    fn backoff_doubles_up_to_thirty_minutes() {
        assert_eq!(backoff_seconds(1), 60);
        assert_eq!(backoff_seconds(3), 240);
        assert_eq!(backoff_seconds(20), 1800);
    }
}
