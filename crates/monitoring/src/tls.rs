use std::sync::{Arc, OnceLock};

use rustls::ClientConfig;
use rustls_platform_verifier::Verifier;

/// Un client HTTP est construit à chaque vérification, pour épingler la connexion sur les adresses
/// validées. Sans cette configuration partagée, chacun relirait tous les certificats racine du
/// système : ils ne sont lus qu'une fois par processus.
pub(crate) fn client_builder() -> reqwest::ClientBuilder {
    static CONFIG: OnceLock<Option<ClientConfig>> = OnceLock::new();

    match CONFIG.get_or_init(shared_config) {
        Some(config) => reqwest::Client::builder().tls_backend_preconfigured(config.clone()),
        None => {
            let _ = rustls::crypto::ring::default_provider().install_default();
            reqwest::Client::builder()
        }
    }
}

fn shared_config() -> Option<ClientConfig> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Verifier::new(Arc::clone(&provider)).ok()?;
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .ok()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    // reqwest ne renseigne ALPN que sur la configuration qu'il construit lui-même.
    config.alpn_protocols = vec![b"http/1.1".to_vec()];

    Some(config)
}

const TAG_SEQUENCE: u8 = 0x30;
const TAG_CONTEXT_0: u8 = 0xa0;
const TAG_UTC_TIME: u8 = 0x17;
const TAG_GENERALIZED_TIME: u8 = 0x18;

/// Fin de validité (`notAfter`) d'un certificat X.509 encodé en DER, en secondes Unix.
pub(crate) fn not_after(der: &[u8]) -> Option<i64> {
    let (_, certificate, _) = read_tlv(der, TAG_SEQUENCE)?;
    let (_, tbs, _) = read_tlv(certificate, TAG_SEQUENCE)?;

    let mut fields = skip_optional(tbs, TAG_CONTEXT_0);
    // Numéro de série, algorithme de signature, émetteur.
    for _ in 0..3 {
        fields = read_any(fields)?.2;
    }

    let (_, validity, _) = read_tlv(fields, TAG_SEQUENCE)?;
    let (_, rest) = read_time(validity)?;
    let (not_after, _) = read_time(rest)?;

    Some(not_after)
}

fn skip_optional(input: &[u8], tag: u8) -> &[u8] {
    read_tlv(input, tag).map_or(input, |(_, _, rest)| rest)
}

fn read_tlv(input: &[u8], expected_tag: u8) -> Option<(u8, &[u8], &[u8])> {
    let (tag, content, rest) = read_any(input)?;

    (tag == expected_tag).then_some((tag, content, rest))
}

fn read_any(input: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, input) = input.split_first()?;
    let (&first, input) = input.split_first()?;

    let (length, input) = if first < 0x80 {
        (usize::from(first), input)
    } else {
        let size = usize::from(first & 0x7f);
        if size == 0 || size > size_of::<usize>() || input.len() < size {
            return None;
        }
        let (bytes, input) = input.split_at(size);
        let length = bytes.iter().fold(0usize, |acc, byte| (acc << 8) | usize::from(*byte));
        (length, input)
    };

    if input.len() < length {
        return None;
    }
    let (content, rest) = input.split_at(length);

    Some((tag, content, rest))
}

fn read_time(input: &[u8]) -> Option<(i64, &[u8])> {
    let (tag, content, rest) = read_any(input)?;
    let text = std::str::from_utf8(content).ok()?.strip_suffix('Z')?;

    let (year, remainder) = match tag {
        TAG_UTC_TIME => {
            let year: i64 = text.get(..2)?.parse().ok()?;
            (if year < 50 { 2000 + year } else { 1900 + year }, text.get(2..)?)
        }
        TAG_GENERALIZED_TIME => (text.get(..4)?.parse().ok()?, text.get(4..)?),
        _ => return None,
    };

    let field = |range: std::ops::Range<usize>| -> Option<i64> {
        let digits = remainder.get(range)?;
        digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };
    let (month, day, hour, minute, second) = (field(0..2)?, field(2..4)?, field(4..6)?, field(6..8)?, field(8..10)?);
    if remainder.len() != 10 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }

    let timestamp = days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second;

    Some((timestamp, rest))
}

/// Nombre de jours depuis 1970-01-01 (algorithme de Howard Hinnant).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;

    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_generalized_time_from_a_real_certificate() {
        let der = include_bytes!("../tests/fixtures/cert.der");

        assert_eq!(not_after(der), Some(4_950_357_154));
    }

    #[test]
    fn reads_utc_time_from_a_real_certificate() {
        let der = include_bytes!("../tests/fixtures/short.der");

        assert_eq!(not_after(der), Some(1_828_292_894));
    }

    #[test]
    fn malformed_input_never_panics() {
        let der = include_bytes!("../tests/fixtures/cert.der");

        assert_eq!(not_after(&[]), None);
        assert_eq!(not_after(&[0x30, 0x84, 0xff, 0xff, 0xff, 0xff]), None);
        for end in 0..der.len() {
            let _ = not_after(&der[..end]);
        }
    }
}
