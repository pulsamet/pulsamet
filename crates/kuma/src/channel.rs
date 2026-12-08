use serde_json::{Value, json};

use crate::error::ImportError;
use crate::model::{ChannelKind, ImportedChannel};
use crate::raw::Record;

/// Réglages Kuma sans équivalent, signalés par leur seul nom quand ils sont renseignés.
const IGNORED_SETTINGS: [(&str, &[&str]); 5] = [
    ("discord", &["discordUsername", "discordPrefixMessage"]),
    (
        "telegram",
        &[
            "telegramMessageThreadID",
            "telegramSendSilently",
            "telegramProtectContent",
        ],
    ),
    (
        "slack",
        &["slackchannel", "slackusername", "slackiconemo", "slackchannelnotify"],
    ),
    ("webhook", &["webhookAdditionalHeaders", "webhookCustomBody"]),
    ("smtp", &["smtpCC", "smtpBCC"]),
];

/// Un canal converti : le type et les réglages Pulsamet, ou la raison du refus.
struct Converted {
    kind: ChannelKind,
    settings: Value,
    secrets: Vec<String>,
}

pub(crate) fn convert(record: &Record) -> Result<ImportedChannel, ImportError> {
    let source_id = record
        .i64("id")
        .ok_or_else(|| ImportError::InvalidStructure("notification sans identifiant".into()))?;
    let name = record
        .str("name")
        .unwrap_or_else(|| format!("Notification {source_id}"));
    let config = record.json(&["config"]).ok().flatten();

    let mut warnings = Vec::new();
    let converted = match &config {
        Some(config @ Value::Object(_)) => from_config(config, &mut warnings),
        _ => Err("Configuration de la notification illisible".to_owned()),
    };
    let (kind, settings, secrets) = match converted {
        Ok(Converted {
            kind,
            settings,
            secrets,
        }) => (Ok(kind), settings, secrets),
        Err(reason) => (Err(reason), Value::Null, Vec::new()),
    };
    Ok(ImportedChannel {
        source_id,
        name,
        active: record.bool("active").unwrap_or(true),
        kind,
        settings,
        secrets,
        warnings,
    })
}

fn text(config: &Value, key: &str) -> Option<String> {
    config
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn from_config(config: &Value, warnings: &mut Vec<String>) -> Result<Converted, String> {
    let kuma_type = text(config, "type").unwrap_or_default();
    warn_ignored(config, &kuma_type, warnings);
    match kuma_type.as_str() {
        "discord" => webhook_like(config, "discordWebhookUrl", ChannelKind::Discord),
        "slack" => webhook_like(config, "slackwebhookURL", ChannelKind::Slack),
        "webhook" => generic_webhook(config, warnings),
        "telegram" => telegram(config),
        "smtp" => email(config, warnings),
        "" => Err("Type de notification absent".to_owned()),
        other => Err(format!("Type de notification « {other} » non pris en charge")),
    }
}

fn warn_ignored(config: &Value, kuma_type: &str, warnings: &mut Vec<String>) {
    let Some((_, keys)) = IGNORED_SETTINGS.iter().find(|(kind, _)| *kind == kuma_type) else {
        return;
    };
    for key in *keys {
        let present = match config.get(*key) {
            Some(Value::String(text)) => !text.trim().is_empty(),
            Some(Value::Bool(flag)) => *flag,
            Some(Value::Null) | None => false,
            Some(_) => true,
        };
        if present {
            warnings.push(format!("Réglage « {key} » non importé"));
        }
    }
}

fn valid_url(config: &Value, key: &str) -> Result<String, String> {
    text(config, key)
        .filter(|url| {
            let url = url.to_ascii_lowercase();
            url.starts_with("https://") || url.starts_with("http://")
        })
        .ok_or_else(|| "URL du webhook absente ou invalide".to_owned())
}

fn webhook_like(config: &Value, key: &str, kind: ChannelKind) -> Result<Converted, String> {
    Ok(Converted {
        kind,
        settings: json!({ "webhook_url": valid_url(config, key)? }),
        secrets: vec![key.to_owned()],
    })
}

/// Le secret HMAC des webhooks Pulsamet est généré par Pulsamet, jamais repris de Kuma.
fn generic_webhook(config: &Value, warnings: &mut Vec<String>) -> Result<Converted, String> {
    let url = valid_url(config, "webhookURL")?;
    if let Some(content_type) = text(config, "webhookContentType").filter(|t| t != "json") {
        warnings.push(format!(
            "Type de contenu « {content_type} » ignoré : Pulsamet envoie du JSON"
        ));
    }
    Ok(Converted {
        kind: ChannelKind::Webhook,
        settings: json!({ "url": url }),
        secrets: vec!["webhookURL".to_owned()],
    })
}

fn telegram(config: &Value) -> Result<Converted, String> {
    let token = text(config, "telegramBotToken").ok_or("Jeton du bot Telegram absent")?;
    let chat_id = text(config, "telegramChatID").ok_or("Identifiant de conversation Telegram absent")?;
    Ok(Converted {
        kind: ChannelKind::Telegram,
        settings: json!({ "bot_token": token, "chat_id": chat_id }),
        secrets: vec!["telegramBotToken".to_owned()],
    })
}

/// Les identifiants SMTP de Kuma ne sont pas repris : Pulsamet envoie via son propre SMTP.
fn email(config: &Value, warnings: &mut Vec<String>) -> Result<Converted, String> {
    let all = text(config, "smtpTo").unwrap_or_default();
    let (valid, invalid): (Vec<&str>, Vec<&str>) = all
        .split([',', ';'])
        .map(str::trim)
        .filter(|address| !address.is_empty())
        .partition(|address| address.contains('@'));
    if !invalid.is_empty() {
        warnings.push(format!("{} destinataire(s) invalide(s) ignoré(s)", invalid.len()));
    }
    if valid.is_empty() {
        return Err("Aucun destinataire e-mail valide".to_owned());
    }
    Ok(Converted {
        kind: ChannelKind::Email,
        settings: json!({ "recipients": valid }),
        secrets: Vec::new(),
    })
}
