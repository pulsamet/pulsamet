use laravel::db::Json;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::Site;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum SiteAlertKind {
    /// Le script de suivi ne remonte presque plus de visites alors que Cloudflare en voit.
    TrackingMissing,
    /// Les visiteurs reçoivent des erreurs 5xx que les moniteurs ne voient pas forcément.
    VisitorErrors,
}

/// Alerte croisée d'un site : au plus une ouverte par type.
#[model(table = "site_alerts")]
pub struct SiteAlert {
    pub id: i64,
    pub site_id: i64,
    pub kind: SiteAlertKind,
    pub opened_at: Timestamp,
    pub resolved_at: Option<Timestamp>,
    pub details: Json<Value>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub site: BelongsTo<Site>,
}
