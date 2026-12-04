use std::net::IpAddr;

use laravel::db;
use pulsamet_collector::BotHit;

/// The IP lets an operator block a crawler; it is not kept when the visitor may have been a person.
pub async fn record_bot(site_id: i64, hit: &BotHit, ip: IpAddr) -> laravel::Result<()> {
    let (bot, path) = (&hit.name, &hit.path);
    let ip = (!hit.possibly_human).then(|| ip.to_string());
    let occurred_at = laravel::now().timestamp();

    db::query!(
        "INSERT INTO bot_hits (site_id, bot, path, ip, occurred_at)
        VALUES ({site_id}, {bot}, {path}, {ip}, {occurred_at})"
    )
    .insert()
    .await?;

    Ok(())
}
