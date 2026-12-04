use laravel::time::{Timestamp, ToSpan, civil};

use crate::models::{BackupFrequency, BackupSetting};

/// Le dernier créneau planifié atteint à `now`, dans le fuseau des réglages.
pub fn latest_slot(setting: &BackupSetting, now: Timestamp) -> laravel::Result<Option<Timestamp>> {
    let slots = slots_around(setting, now)?;

    Ok(slots.into_iter().filter(|slot| *slot <= now).max())
}

pub fn next_slot(setting: &BackupSetting, now: Timestamp) -> laravel::Result<Option<Timestamp>> {
    let slots = slots_around(setting, now)?;

    Ok(slots.into_iter().filter(|slot| *slot > now).min())
}

/// Un créneau est dû s'il est passé depuis la dernière planification : un serveur arrêté plusieurs
/// jours ne rattrape qu'une seule sauvegarde.
pub fn is_due(setting: &BackupSetting, now: Timestamp) -> laravel::Result<bool> {
    let Some(last) = setting.last_scheduled_at else {
        return Ok(false);
    };

    Ok(latest_slot(setting, now)?.is_some_and(|slot| slot > last))
}

fn slots_around(setting: &BackupSetting, now: Timestamp) -> laravel::Result<Vec<Timestamp>> {
    if setting.frequency == BackupFrequency::Off {
        return Ok(Vec::new());
    }

    let (hour, minute) = parse_time(&setting.time)?;
    let today = now.in_tz(&setting.timezone)?.date();

    (-8_i64..=8)
        .map(|offset| today.checked_add(offset.days()))
        .filter_map(Result::ok)
        .filter(|day| {
            setting.frequency == BackupFrequency::Daily
                || i16::from(day.weekday().to_monday_one_offset()) == setting.weekday
        })
        .map(|day| {
            let slot = day.at(hour, minute, 0, 0).in_tz(&setting.timezone)?;

            Ok(slot.timestamp())
        })
        .collect()
}

fn parse_time(time: &str) -> laravel::Result<(i8, i8)> {
    let parsed = civil::Time::strptime("%H:%M", time)
        .map_err(|error| laravel::Error::msg(format!("Heure de sauvegarde invalide : {error}")))?;

    Ok((parsed.hour(), parsed.minute()))
}
