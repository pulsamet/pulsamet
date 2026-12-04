use laravel::model::update;
use laravel::prelude::*;

use crate::models::{BackupFrequency, BackupPolicy, BackupSetting};

#[laravel::input]
#[validate(authorize(BackupPolicy::manage))]
pub struct UpdateSchedule {
    frequency: BackupFrequency,
    #[validate(required, regex(r"\A([01][0-9]|2[0-3]):[0-5][0-9]\z"))]
    time: String,
    #[validate(required, min_value(1), max_value(7))]
    weekday: i16,
    #[validate(required, timezone)]
    timezone: String,
    #[validate(required, min_value(1), max_value(365))]
    keep: i32,
}

/// Enregistrer repart de maintenant : un créneau déjà passé aujourd'hui ne déclenche rien.
pub async fn update(Valid(input): Valid<UpdateSchedule>) -> laravel::Result<Redirect> {
    let mut setting = BackupSetting::current().await?;
    update!(setting {
        frequency: input.frequency,
        time: input.time,
        weekday: input.weekday,
        timezone: input.timezone,
        keep: input.keep,
        last_scheduled_at: Some(laravel::now())
    })
    .await?;

    Ok(Redirect::back().with("status", "Planification des sauvegardes enregistrée."))
}
