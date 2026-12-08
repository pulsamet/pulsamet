mod common;

use common::{EXPORT_1_23, assert_no_secret_leak, channel, http, monitor, reasons};
use pulsamet_kuma::{ChannelKind, ImportError, Limits, SourceFormat, parse_json, parse_json_with_limits};
use pulsamet_monitoring::{AssertionOperator, Auth, ContentMode, DnsTarget, Method, RecordType, Target};
use serde_json::json;

fn export() -> pulsamet_kuma::KumaBackup {
    parse_json(EXPORT_1_23).unwrap()
}

#[test]
fn reads_version_format_and_groups() {
    let backup = export();
    assert_eq!(backup.format, SourceFormat::Json);
    assert_eq!(backup.version.as_deref(), Some("1.23.16"));
    assert_eq!(backup.groups.len(), 1);
    assert_eq!(backup.groups[0].name, "Production");
    assert_eq!(backup.monitors.len(), 11);
    assert!(backup.monitors.iter().all(|m| m.kuma_type != "group"));
    assert!(backup.heartbeats.is_empty());
}

#[test]
fn converts_http_with_headers_body_and_basic_auth() {
    let backup = export();
    let api = monitor(&backup, 2);
    let target = http(&backup, 2);

    assert_eq!(target.method, Method::Post);
    assert_eq!(target.url, "https://api.example.test/health");
    assert!(target.headers.contains(&("X-Api-Key".into(), "api-key-secret".into())));
    assert_eq!(target.body.as_deref(), Some("{\"ping\": true}"));
    assert_eq!(target.expected_status, vec![(200, 299), (301, 301)]);
    assert_eq!(target.max_redirects, 5);
    assert_eq!(
        target.auth,
        Auth::Basic {
            username: "monitor".into(),
            password: "hunter2-secret".into()
        }
    );
    assert_eq!(api.group_source_id, Some(1));
    assert_eq!((api.interval_seconds, api.retry_interval_seconds), (30, 15));
    assert_eq!((api.max_retries, api.timeout_seconds), (2, 24));
    assert_eq!(api.channel_source_ids, vec![1, 2]);
    assert!(api.secrets.contains(&"basic_auth_pass".to_owned()));
    assert!(api.secrets.contains(&"header:X-Api-Key".to_owned()));
    assert!(!api.secrets.contains(&"header:Accept".to_owned()));
}

#[test]
fn lists_ignored_settings_as_warnings() {
    let backup = export();
    let warnings = monitor(&backup, 2).warnings.join("|");
    for expected in ["ignoreTls", "expiration", "resendInterval", "tags"] {
        assert!(warnings.contains(expected), "{expected} absent de {warnings}");
    }
}

#[test]
fn converts_inverted_keyword_and_caps_redirects() {
    let backup = export();
    let target = http(&backup, 3);
    let content = target.content.as_ref().unwrap();
    assert_eq!(content.mode, ContentMode::Absent);
    assert_eq!(content.text, "Maintenance en cours");
    assert_eq!(target.max_redirects, 10);
    assert!(monitor(&backup, 3).warnings.iter().any(|w| w.contains("limitées à 10")));
}

#[test]
fn converts_simple_json_query_to_jsonpath_assertion() {
    let backup = export();
    let assertion = &http(&backup, 4).assertions[0];
    assert_eq!(assertion.path, "$.data.services[0].status");
    assert_eq!(assertion.operator, AssertionOperator::Equals);
    assert_eq!(assertion.value, Some(json!("ok")));
}

#[test]
fn converts_port_ping_and_dns() {
    let backup = export();
    assert_eq!(
        monitor(&backup, 5).target,
        Ok(Target::Tcp {
            host: "db.example.test".into(),
            port: 5432
        })
    );
    assert_eq!(
        monitor(&backup, 6).target,
        Ok(Target::Icmp {
            host: "gw.example.test".into()
        })
    );
    assert!(!monitor(&backup, 6).active);
    assert_eq!(
        monitor(&backup, 7).target,
        Ok(Target::Dns(DnsTarget {
            name: "example.test".into(),
            record_type: RecordType::Mx,
            expected: None,
            resolver: Some("9.9.9.9:53".parse().unwrap()),
        }))
    );
}

#[test]
fn unsupported_types_are_never_converted_to_http() {
    let backup = export();
    assert_eq!(reasons(&backup, 8), ["Type « docker » non pris en charge"]);
    assert_eq!(reasons(&backup, 9), ["Type « push » non pris en charge"]);
}

#[test]
fn flags_incompatible_http_settings() {
    let backup = export();
    assert!(reasons(&backup, 10)[0].contains("JSONata"));
    assert!(reasons(&backup, 11)[0].contains("inversé"));
    assert!(reasons(&backup, 12)[0].contains("non JSON"));
}

#[test]
fn normalizes_channels() {
    let backup = export();

    let discord = channel(&backup, 1);
    assert_eq!(discord.kind, Ok(ChannelKind::Discord));
    assert_eq!(
        discord.settings,
        json!({ "webhook_url": "https://discord.com/api/webhooks/111/discord-token-secret" })
    );
    assert!(discord.warnings.iter().any(|w| w.contains("discordUsername")));

    let telegram = channel(&backup, 2);
    assert_eq!(telegram.kind, Ok(ChannelKind::Telegram));
    assert_eq!(
        telegram.settings,
        json!({ "bot_token": "123456:telegram-token-secret", "chat_id": "-100200300" })
    );

    let slack = channel(&backup, 3);
    assert_eq!(slack.kind, Ok(ChannelKind::Slack));
    assert!(
        slack.settings["webhook_url"]
            .as_str()
            .unwrap()
            .contains("slack-token-secret")
    );

    let webhook = channel(&backup, 4);
    assert_eq!(webhook.kind, Ok(ChannelKind::Webhook));
    assert_eq!(
        webhook.settings["url"],
        "https://hooks.example.test/in/webhook-token-secret"
    );
    assert!(webhook.warnings.iter().any(|w| w.contains("form-data")));
}

#[test]
fn smtp_keeps_recipients_but_not_credentials() {
    let backup = export();
    let mail = channel(&backup, 5);
    assert_eq!(mail.kind, Ok(ChannelKind::Email));
    assert_eq!(
        mail.settings,
        json!({ "recipients": ["ops@example.test", "astreinte@example.test"] })
    );
    assert!(!mail.settings.to_string().contains("smtp-password-secret"));
    assert!(mail.warnings.iter().any(|w| w.contains("invalide")));
    assert!(mail.warnings.iter().any(|w| w.contains("smtpCC")));
}

#[test]
fn unsupported_channels_carry_no_settings() {
    let backup = export();
    let pushover = channel(&backup, 6);
    assert!(!pushover.active);
    assert_eq!(
        pushover.kind,
        Err("Type de notification « pushover » non pris en charge".into())
    );
    assert!(pushover.settings.is_null());
}

#[test]
fn report_and_debug_never_contain_secrets() {
    let backup = export();
    assert_no_secret_leak(&backup);

    let report = serde_json::to_value(backup.report()).unwrap();
    let api = &report["monitors"][0];
    assert_eq!(api["source_id"], 2);
    assert_eq!(api["compatible"], true);
    assert!(
        api["secrets_to_reconfigure"]
            .as_array()
            .unwrap()
            .contains(&json!("basic_auth_pass"))
    );
    let docker = report["monitors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["source_id"] == 8)
        .unwrap();
    assert_eq!(docker["compatible"], false);
}

#[test]
fn rejects_malformed_json() {
    assert!(matches!(
        parse_json(b"{\"monitorList\": [").unwrap_err(),
        ImportError::InvalidJson(_)
    ));
    assert!(matches!(
        parse_json(b"\xff\xfe\x00").unwrap_err(),
        ImportError::InvalidJson(_)
    ));
}

#[test]
fn rejects_unexpected_structures() {
    for body in [
        &b"[]"[..],
        b"{}",
        b"{\"monitorList\": {}}",
        b"{\"monitorList\": [1]}",
        b"{\"monitorList\": [{\"name\": \"sans id\", \"type\": \"http\"}]}",
        b"{\"monitorList\": [], \"notificationList\": [\"x\"]}",
    ] {
        assert!(
            matches!(parse_json(body).unwrap_err(), ImportError::InvalidStructure(_)),
            "{}",
            String::from_utf8_lossy(body)
        );
    }
}

#[test]
fn enforces_limits() {
    let too_large = Limits {
        max_bytes: 100,
        ..Limits::default()
    };
    assert!(matches!(
        parse_json_with_limits(EXPORT_1_23, &too_large).unwrap_err(),
        ImportError::TooLarge { max: 100, .. }
    ));

    let too_many = Limits {
        max_monitors: 3,
        ..Limits::default()
    };
    assert!(matches!(
        parse_json_with_limits(EXPORT_1_23, &too_many).unwrap_err(),
        ImportError::TooManyMonitors { count: 12, max: 3 }
    ));
}

#[test]
fn survives_deeply_nested_input() {
    let nested = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
    assert!(parse_json(nested.as_bytes()).is_err());
}
