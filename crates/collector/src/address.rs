use url::Url;
use url::form_urlencoded::byte_serialize;

const MAX_QUERY_LEN: usize = 512;
const MAX_VALUE_LEN: usize = 100;
const MIN_TOKEN_LEN: usize = 16;
const MASK: &str = "***";

const SENSITIVE_NAMES: [&str; 26] = [
    "accesskey",
    "address",
    "adresse",
    "apikey",
    "auth",
    "authorization",
    "code",
    "firstname",
    "fullname",
    "hash",
    "iban",
    "jwt",
    "key",
    "lastname",
    "licensekey",
    "mail",
    "mdp",
    "nom",
    "otp",
    "pass",
    "pin",
    "prenom",
    "privatekey",
    "pwd",
    "sid",
    "sig",
];
const SENSITIVE_FRAGMENTS: [&str; 12] = [
    "courriel",
    "credential",
    "email",
    "jeton",
    "motdepasse",
    "passwd",
    "password",
    "phone",
    "secret",
    "session",
    "signature",
    "token",
];

/// Identifiants de clic publicitaire : uniques par visiteur, ils permettraient de le suivre.
const CLICK_IDS: [&str; 16] = [
    "_ga",
    "_gl",
    "dclid",
    "fbclid",
    "gbraid",
    "gclid",
    "igshid",
    "li_fat_id",
    "mc_cid",
    "mc_eid",
    "msclkid",
    "srsltid",
    "ttclid",
    "twclid",
    "wbraid",
    "yclid",
];

/// Paramètres de la page, encodés, sans les `utm_*` (stockés à part) ni les identifiants de clic.
/// La valeur d'un paramètre sensible est masquée : le nom seul suffit à reconnaître la page.
pub fn page_query(url: &Url) -> String {
    let mut query = String::new();
    for (name, value) in url.query_pairs() {
        let lowercase = name.to_lowercase();
        if name.is_empty()
            || lowercase.starts_with("utm_")
            || CLICK_IDS.contains(&lowercase.as_str())
            || looks_private(&name)
        {
            continue;
        }

        let value = if !value.is_empty() && (is_sensitive(&lowercase) || looks_private(&value)) {
            MASK
        } else {
            value.as_ref()
        };
        let pair = encode(&name, value);
        if query.len() + pair.len() >= MAX_QUERY_LEN {
            break;
        }
        if !query.is_empty() {
            query.push('&');
        }
        query.push_str(&pair);
    }

    query
}

fn encode(name: &str, value: &str) -> String {
    let mut pair: String = byte_serialize(name.as_bytes()).collect();
    if !value.is_empty() {
        pair.push('=');
        pair.extend(byte_serialize(value.as_bytes()));
    }

    pair
}

fn is_sensitive(lowercase_name: &str) -> bool {
    let name: String = lowercase_name.chars().filter(|char| char.is_alphanumeric()).collect();

    SENSITIVE_NAMES.contains(&name.as_str()) || SENSITIVE_FRAGMENTS.iter().any(|fragment| name.contains(fragment))
}

/// Un e-mail, un texte trop long ou un jeton peut se trouver sous n'importe quel nom de paramètre.
fn looks_private(text: &str) -> bool {
    text.contains('@')
        || text.chars().count() > MAX_VALUE_LEN
        || text.split(|char: char| !char.is_alphanumeric()).any(looks_like_token)
}

fn looks_like_token(word: &str) -> bool {
    let kinds = [char::is_lowercase, char::is_uppercase, char::is_numeric];

    word.chars().count() >= MIN_TOKEN_LEN && kinds.iter().filter(|kind| word.chars().any(**kind)).count() >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(raw: &str) -> String {
        page_query(&Url::parse(&format!("https://example.com/listes?{raw}")).unwrap())
    }

    #[test]
    fn useful_parameters_are_kept_in_their_order() {
        assert_eq!(query("scope=mine&page=2"), "scope=mine&page=2");
        assert_eq!(
            query("q=star%20wars&genre=com%C3%A9die"),
            "q=star+wars&genre=com%C3%A9die"
        );
        assert_eq!(
            query("film=avengers-doomsday-1003596&compact"),
            "film=avengers-doomsday-1003596&compact"
        );
        assert_eq!(query(""), "");
    }

    #[test]
    fn campaign_parameters_and_click_identifiers_are_dropped() {
        assert_eq!(
            query("utm_source=news&scope=mine&fbclid=IwAR0abc&GCLID=x"),
            "scope=mine"
        );
    }

    #[test]
    fn sensitive_values_are_masked_whatever_the_parameter_is_called() {
        assert_eq!(query("reset_token=abc&scope=mine"), "reset_token=***&scope=mine");
        assert_eq!(
            query("userEmail=a&api-key=b&code=c"),
            "userEmail=***&api-key=***&code=***"
        );
        assert_eq!(query("q=jean%40example.com"), "q=***");
        assert_eq!(query("ref=9f86d081884c7d659a2feaa0c55ad015"), "ref=***");
        assert_eq!(query("data=eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0"), "data=***");
        assert_eq!(query(&format!("note={}", "a".repeat(101))), "note=***");
        assert_eq!(query("jean%40example.com&scope=mine"), "scope=mine");
        assert_eq!(query("author=tolkien"), "author=tolkien");
    }

    #[test]
    fn a_long_query_stops_at_a_whole_parameter() {
        let raw: Vec<String> = (0..100).map(|index| format!("filtre{index}=valeur")).collect();
        let kept = query(&raw.join("&"));

        assert!(kept.len() <= MAX_QUERY_LEN);
        assert!(raw.join("&").starts_with(&kept));
        assert!(kept.ends_with("=valeur"));
    }
}
