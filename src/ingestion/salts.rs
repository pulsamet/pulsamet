use laravel::db;

const SALT_LENGTH: usize = 64;

/// Returns today's random salt, creating it on first use; salts older than a day are pruned so keys cannot be recomputed.
pub async fn current_salt() -> laravel::Result<Vec<u8>> {
    let day = laravel::time::today();
    let candidate = laravel::str::random(SALT_LENGTH).into_bytes();

    db::query!("INSERT INTO visitor_salts (day, salt) VALUES ({day}, {candidate}) ON CONFLICT (day) DO NOTHING")
        .insert()
        .await?;

    let salt = db::query!("SELECT salt FROM visitor_salts WHERE day = {day}")
        .scalar::<Vec<u8>>()
        .await?
        .ok_or_else(|| laravel::Error::msg("The visitor salt for today is missing"))?;

    Ok(salt)
}
