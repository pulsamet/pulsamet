//! Mise en forme partagée par les alertes, les e-mails et les embeds Discord.

pub fn group_digits(value: u64, separator: char) -> String {
    let digits = value.to_string();
    let mut grouped = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(separator);
        }
        grouped.push(digit);
    }

    grouped
}

/// Séparateur de milliers des alertes : espace insécable.
pub fn spaced(value: u64) -> String {
    group_digits(value, '\u{a0}')
}

pub fn plural(count: u64, one: &'static str, many: &'static str) -> &'static str {
    if count > 1 { many } else { one }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_are_grouped_by_three_with_the_given_separator() {
        assert_eq!(group_digits(0, ','), "0");
        assert_eq!(group_digits(999, ','), "999");
        assert_eq!(group_digits(1_234_567, '\u{202f}'), "1\u{202f}234\u{202f}567");
    }

    #[test]
    fn zero_and_one_are_singular() {
        assert_eq!(plural(0, "erreur", "erreurs"), "erreur");
        assert_eq!(plural(1, "erreur", "erreurs"), "erreur");
        assert_eq!(plural(2, "erreur", "erreurs"), "erreurs");
    }
}
