use laravel::db;
use pulsamet_collector::BotHit;

pub async fn record_bot(site_id: i64, hit: &BotHit) -> laravel::Result<()> {
    let (bot, path) = (&hit.name, &hit.path);
    let occurred_at = laravel::now().timestamp();

    db::query!(
        "INSERT INTO bot_hits (site_id, bot, path, occurred_at)
        VALUES ({site_id}, {bot}, {path}, {occurred_at})"
    )
    .insert()
    .await?;

    Ok(())
}
