use laravel::crypt::Encrypted;
use laravel::db;
use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ChannelType {
    Email,
    Discord,
    Telegram,
    Slack,
    Webhook,
    Ntfy,
    Gotify,
    Teams,
    Pushover,
}

impl ChannelType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Email => "E-mail",
            Self::Discord => "Discord",
            Self::Telegram => "Telegram",
            Self::Slack => "Slack",
            Self::Webhook => "Webhook",
            Self::Ntfy => "ntfy",
            Self::Gotify => "Gotify",
            Self::Teams => "Microsoft Teams",
            Self::Pushover => "Pushover",
        }
    }
}

/// Réglages d'un canal : URL de webhook, jeton de bot, secret HMAC… tout est secret, donc chiffré.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, db::Json)]
pub struct ChannelSettings {
    #[serde(default)]
    pub recipients: Vec<String>,
    #[serde(default)]
    pub webhook_url: Option<String>,
    #[serde(default)]
    pub bot_token: Option<String>,
    #[serde(default)]
    pub chat_id: Option<String>,
    #[serde(default)]
    pub signing_secret: Option<String>,
}

#[model(table = "monitor_notification_channels")]
pub struct NotificationChannel {
    pub id: i64,
    pub name: String,
    #[column("type")]
    pub kind: ChannelType,
    #[serde(skip)]
    pub settings: Encrypted<ChannelSettings>,
    /// Indice non secret pour reconnaître le canal (domaine du webhook, destinataires masqués).
    pub hint: Option<String>,
    pub enabled: bool,
    pub is_default: bool,
    pub weekly_digest: bool,
    pub import_batch_id: Option<Uuid>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OutboxStatus {
    Pending,
    Sent,
    Failed,
    /// Abandonné volontairement, par exemple pendant une maintenance.
    Cancelled,
}

#[model(table = "monitor_notification_outbox")]
pub struct OutboxMessage {
    pub id: i64,
    pub event_id: Uuid,
    pub idempotency_key: String,
    pub monitor_id: Option<Uuid>,
    pub incident_id: Option<Uuid>,
    pub channel_id: i64,
    pub event_type: String,
    pub payload: serde_json::Value,
    pub status: OutboxStatus,
    pub attempts: i32,
    pub next_attempt_at: Timestamp,
    pub last_error: Option<String>,
    pub sent_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
