use time::format_description::{self, well_known::Rfc3339};
use time::{OffsetDateTime, PrimitiveDateTime, Time};

const LOCAL_DATETIME: &str = "[year]-[month]-[day] [hour]:[minute]:[second]";
const HOUR_MINUTE: &str = "[hour]:[minute]";

/// Date et heure `YYYY-MM-DD HH:MM:SS` (secondes fractionnaires ignorées) ou RFC 3339.
pub(crate) fn normalize_datetime(raw: &str) -> Option<String> {
    let text = raw.trim();
    if OffsetDateTime::parse(text, &Rfc3339).is_ok() {
        return Some(text.to_owned());
    }
    let local = text.replacen('T', " ", 1);
    let seconds = local.split('.').next()?;
    let format = format_description::parse_borrowed::<2>(LOCAL_DATETIME).ok()?;
    PrimitiveDateTime::parse(seconds, &format).ok()?;
    Some(seconds.to_owned())
}

/// Heure `HH:MM` ou `HH:MM:SS`, ramenée à `HH:MM`.
pub(crate) fn normalize_time_of_day(raw: &str) -> Option<String> {
    let text = raw.trim().get(..5)?;
    let format = format_description::parse_borrowed::<2>(HOUR_MINUTE).ok()?;
    Time::parse(text, &format).ok()?;
    Some(text.to_owned())
}
