use std::net::IpAddr;

use laravel::db;
use pulsamet_collector::BotHit;

const USER_AGENT_MAX_CHARS: usize = 512;

pub async fn record_bot(site_id: i64, hit: &BotHit, ip: IpAddr, user_agent: &str) -> laravel::Result<()> {
    let (bot, path) = (&hit.name, &hit.path);
    let ip = ip.to_string();
    let user_agent: String = user_agent.chars().take(USER_AGENT_MAX_CHARS).collect();
    let occurred_at = laravel::now().timestamp();

    db::query!(
        "INSERT INTO bot_hits (site_id, bot, path, ip, user_agent, occurred_at)
        VALUES ({site_id}, {bot}, {path}, {ip}, {user_agent}, {occurred_at})"
    )
    .insert()
    .await?;

    Ok(())
}
