mod support;

use app::models::{ChannelSettings, ChannelType, Installation, NotificationChannel, User};
use app::monitoring::notifications;
use laravel::http::client;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

const SERVER: &str = "https://93.184.215.14";

fn settings() -> app::config::monitoring::Monitoring {
    laravel::config()
        .section::<app::config::monitoring::Monitoring>()
        .clone()
}

async fn channel(kind: ChannelType, settings: ChannelSettings) -> laravel::Result<NotificationChannel> {
    create!(NotificationChannel {
        name: "Astreinte",
        kind,
        settings: settings,
        enabled: true,
        is_default: false,
        weekly_digest: false,
    })
    .await
}

async fn admin() -> laravel::Result<User> {
    if Installation::query().count().await? == 0 {
        Installation::factory().create().await?;
    }

    User::factory().admin().create().await
}

fn body(request: &client::Request) -> Value {
    request.json().unwrap_or_default()
}

#[laravel::test]
async fn ntfy_posts_to_the_server_root_with_the_topic_and_token(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let channel = channel(
        ChannelType::Ntfy,
        ChannelSettings {
            webhook_url: Some(format!("{SERVER}/alertes/mon-sujet")),
            bot_token: Some("tk_secret".to_owned()),
            ..ChannelSettings::default()
        },
    )
    .await?;

    notifications::test(&channel, &settings()).await.unwrap();

    http.assert_sent_count(1);
    http.assert_sent(|request| {
        let body = body(request);
        request.url() == format!("{SERVER}/alertes")
            && request.has_header("authorization", "Bearer tk_secret")
            && body["topic"] == "mon-sujet"
            && body["title"].as_str().is_some_and(|title| title.contains("Astreinte"))
            && body["message"]
                .as_str()
                .is_some_and(|message| message.contains("reçoit les alertes"))
            && body["priority"] == 3
            && body["tags"] == json!(["warning"])
            && body.get("click").is_none()
    });

    Ok(())
}

#[laravel::test]
async fn gotify_posts_a_message_with_the_application_key(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let channel = channel(
        ChannelType::Gotify,
        ChannelSettings {
            webhook_url: Some(format!("{SERVER}/gotify/")),
            bot_token: Some("app-key".to_owned()),
            ..ChannelSettings::default()
        },
    )
    .await?;

    notifications::test(&channel, &settings()).await.unwrap();

    http.assert_sent_count(1);
    http.assert_sent(|request| {
        let body = body(request);
        request.url() == format!("{SERVER}/gotify/message")
            && request.has_header("x-gotify-key", "app-key")
            && body["priority"] == 5
            && body["message"]
                .as_str()
                .is_some_and(|message| message.contains("reçoit les alertes"))
            && body.get("extras").is_none()
    });

    Ok(())
}

#[laravel::test]
async fn teams_posts_an_adaptive_card(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let channel = channel(
        ChannelType::Teams,
        ChannelSettings {
            webhook_url: Some(format!("{SERVER}/webhook/teams")),
            ..ChannelSettings::default()
        },
    )
    .await?;

    notifications::test(&channel, &settings()).await.unwrap();

    http.assert_sent_count(1);
    http.assert_sent(|request| {
        let body = body(request);
        let attachment = &body["attachments"][0];
        let card = &attachment["content"];
        request.url() == format!("{SERVER}/webhook/teams")
            && body["type"] == "message"
            && attachment["contentType"] == "application/vnd.microsoft.card.adaptive"
            && card["type"] == "AdaptiveCard"
            && card["version"] == "1.4"
            && card["body"][0]["weight"] == "Bolder"
            && card["body"][1]["wrap"] == true
            && card.get("actions").is_none()
    });

    Ok(())
}

#[laravel::test]
async fn pushover_posts_to_the_fixed_api_with_both_keys(_app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let channel = channel(
        ChannelType::Pushover,
        ChannelSettings {
            bot_token: Some("app-token".to_owned()),
            chat_id: Some("user-key".to_owned()),
            ..ChannelSettings::default()
        },
    )
    .await?;

    notifications::test(&channel, &settings()).await.unwrap();

    http.assert_sent_count(1);
    http.assert_sent(|request| {
        let body = body(request);
        request.url() == "https://api.pushover.net/1/messages.json"
            && body["token"] == "app-token"
            && body["user"] == "user-key"
            && body["priority"] == 0
            && body["message"]
                .as_str()
                .is_some_and(|message| message.contains("reçoit les alertes"))
            && body.get("url").is_none()
    });

    Ok(())
}

#[laravel::test]
async fn incomplete_channel_configurations_are_refused(app: Application) -> laravel::Result<()> {
    let admin = admin().await?;
    let invalid = [
        json!({ "type": "ntfy", "webhook_url": "https://ntfy.sh/" }),
        json!({ "type": "gotify", "webhook_url": "https://gotify.example.com" }),
        json!({ "type": "teams", "webhook_url": "http://example.webhook.office.com/hook" }),
        json!({ "type": "pushover", "bot_token": "app-token" }),
    ];

    for mut channel in invalid {
        channel["name"] = json!("Incomplet");
        app.post("/monitor-channels")
            .acting_as(&admin)
            .json(channel)
            .await
            .assert_status(422);
    }
    app.assert_database_count("monitor_notification_channels", 0).await;

    Ok(())
}
