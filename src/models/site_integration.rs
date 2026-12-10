use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use pulsamet_cloudflare::Capabilities;
use serde::{Deserialize, Serialize};

use crate::models::Site;

pub const CLOUDFLARE: &str = "cloudflare";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
pub enum IntegrationStatus {
    /// Premier import en cours.
    #[serde(rename = "synchronisation")]
    Syncing,
    #[serde(rename = "actif")]
    Active,
    /// Jamais stocké : déduit de la dernière synchronisation réussie.
    #[serde(rename = "en_retard")]
    Late,
    /// Token refusé (`401` ou `403`) : la synchronisation est arrêtée.
    #[serde(rename = "a_reconnecter")]
    NeedsReconnect,
    /// Token effacé à la demande, données importées conservées.
    #[serde(rename = "deconnecte")]
    Disconnected,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct IntegrationConfig {
    pub zone_id: String,
    pub zone_name: String,
    #[serde(default)]
    pub plan: Option<String>,
    /// Hostnames de la zone à écarter, par exemple un sous-domaine qui a son propre site.
    #[serde(default)]
    pub excluded_hosts: Vec<String>,
    /// Hostnames importés à la dernière synchronisation.
    #[serde(default)]
    pub hostnames: Vec<String>,
    /// Domaines du site hors de la zone, écartés de l'import.
    #[serde(default)]
    pub ignored_hosts: Vec<String>,
}

/// État d'un dataset : jusqu'où il est importé et ce qui s'est mal passé.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DatasetState {
    /// Fin de la période importée, secondes Unix.
    #[serde(default)]
    pub covered_until: Option<i64>,
    /// Début de la période rattrapée vers le passé, secondes Unix.
    #[serde(default)]
    pub backfilled_from: Option<i64>,
    #[serde(default)]
    pub failures: u32,
    #[serde(default)]
    pub last_error: Option<String>,
    /// Nœuds refusés par la zone, ignorés jusqu'au prochain test.
    #[serde(default)]
    pub unavailable: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct IntegrationDatasets {
    #[serde(default)]
    pub http: DatasetState,
    #[serde(default)]
    pub security: DatasetState,
}

#[model(table = "site_integrations")]
pub struct SiteIntegration {
    pub id: i64,
    pub site_id: i64,
    pub provider: String,
    #[serde(skip)]
    pub credentials: Option<Encrypted<String>>,
    pub credential_hint: Option<String>,
    #[default]
    pub generation: i32,
    pub config: Json<IntegrationConfig>,
    pub capabilities: Option<Json<Capabilities>>,
    #[default]
    pub datasets: Json<IntegrationDatasets>,
    #[default]
    pub status: IntegrationStatus,
    pub last_success_at: Option<Timestamp>,
    pub next_sync_at: Option<Timestamp>,
    pub lease_until: Option<Timestamp>,
    pub connected_by: Option<i64>,
    pub connected_at: Timestamp,
    pub credential_changed_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub site: BelongsTo<Site>,
}

#[factory(SiteIntegration)]
pub struct SiteIntegrationFactory;

impl SiteIntegrationFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<SiteIntegration> {
        let token = fake.alphanumeric(40);
        let config = Json(IntegrationConfig {
            zone_id: fake.alphanumeric(32).to_lowercase(),
            zone_name: "example.test".to_owned(),
            ..IntegrationConfig::default()
        });

        create!(SiteIntegration {
            site: Site::factory(),
            provider: CLOUDFLARE,
            credentials: Some(token.clone()),
            credential_hint: Some(token[token.len() - 4..].to_owned()),
            config,
            connected_at: laravel::now().timestamp(),
            credential_changed_at: laravel::now().timestamp(),
        })
    }
}
