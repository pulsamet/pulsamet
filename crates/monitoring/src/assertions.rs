//! Évaluation des assertions sur un document JSON.
//!
//! Deux syntaxes de chemin sont acceptées :
//!
//! - **JSONPath, sous-ensemble** : `$` (racine), `.nom`, `['nom']` ou `["nom"]`, `[index]` avec un
//!   entier positif ou nul. Un nom après un point ne contient que des lettres ASCII, chiffres, `_` et `-` ;
//!   les noms quotés ne peuvent pas contenir leur guillemet. Rien d'autre n'est accepté : ni joker, ni
//!   filtre, ni descente récursive (`..`), ni tranche, ni index négatif.
//! - **JSON Pointer** (RFC 6901) : la chaîne vide désigne la racine, sinon le chemin commence par `/`.
//!   `~0` encode `~` et `~1` encode `/`.

use serde_json::Value;

use crate::config::{AssertionOperator, JsonAssertion};

#[derive(Debug, PartialEq)]
enum Segment {
    Key(String),
    Index(usize),
}

#[derive(Debug, PartialEq)]
enum Path<'a> {
    JsonPath(Vec<Segment>),
    Pointer(&'a str),
}

/// Vérifie qu'un chemin est supporté, sans l'évaluer.
pub fn validate_path(path: &str) -> Result<(), String> {
    parse(path).map(drop)
}

/// Évalue une assertion. `Err` signifie que le résultat est indéterminé (chemin invalide, valeur attendue manquante).
pub fn evaluate(document: &Value, assertion: &JsonAssertion) -> Result<bool, String> {
    use AssertionOperator::*;

    let path = parse(&assertion.path)?;
    let actual = lookup(document, &path);

    let expected = match assertion.operator {
        Exists => return Ok(actual.is_some()),
        NotExists => return Ok(actual.is_none()),
        _ => assertion
            .value
            .as_ref()
            .ok_or_else(|| "Valeur attendue manquante".to_string())?,
    };
    let Some(actual) = actual else {
        return Ok(false);
    };

    Ok(match assertion.operator {
        Equals => json_equals(actual, expected),
        NotEquals => !json_equals(actual, expected),
        GreaterThan | GreaterOrEqual | LessThan | LessOrEqual => {
            let (Some(actual), Some(expected)) = (actual.as_f64(), expected.as_f64()) else {
                return Ok(false);
            };
            match assertion.operator {
                GreaterThan => actual > expected,
                GreaterOrEqual => actual >= expected,
                LessThan => actual < expected,
                _ => actual <= expected,
            }
        }
        Exists | NotExists => unreachable!("traités plus haut"),
    })
}

fn lookup<'a>(document: &'a Value, path: &Path) -> Option<&'a Value> {
    match path {
        Path::Pointer(pointer) => document.pointer(pointer),
        Path::JsonPath(segments) => segments.iter().try_fold(document, |current, segment| match segment {
            Segment::Key(key) => current.get(key.as_str()),
            Segment::Index(index) => current.get(*index),
        }),
    }
}

fn json_equals(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => match (left.as_i64(), right.as_i64()) {
            (Some(left), Some(right)) => left == right,
            _ => left.as_f64() == right.as_f64(),
        },
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len() && left.iter().zip(right).all(|(left, right)| json_equals(left, right))
        }
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .all(|(key, left)| right.get(key).is_some_and(|right| json_equals(left, right)))
        }
        _ => left == right,
    }
}

fn parse(path: &str) -> Result<Path<'_>, String> {
    if path.is_empty() || path.starts_with('/') {
        validate_pointer(path)?;
        return Ok(Path::Pointer(path));
    }

    let rest = path
        .strip_prefix('$')
        .ok_or("Le chemin doit commencer par $ (JSONPath) ou / (JSON Pointer)")?;

    parse_segments(rest).map(Path::JsonPath)
}

fn validate_pointer(pointer: &str) -> Result<(), String> {
    let mut chars = pointer.chars();
    while let Some(character) = chars.next() {
        if character == '~' && !matches!(chars.next(), Some('0' | '1')) {
            return Err("Échappement invalide dans le JSON Pointer : ~ doit être suivi de 0 ou 1".into());
        }
    }

    Ok(())
}

fn parse_segments(mut rest: &str) -> Result<Vec<Segment>, String> {
    let mut segments = Vec::new();

    while !rest.is_empty() {
        let (segment, remaining) = if let Some(after_dot) = rest.strip_prefix('.') {
            parse_name(after_dot)?
        } else if let Some(after_bracket) = rest.strip_prefix('[') {
            parse_bracket(after_bracket)?
        } else {
            return Err("Syntaxe JSONPath non supportée".into());
        };
        segments.push(segment);
        rest = remaining;
    }

    Ok(segments)
}

fn parse_name(input: &str) -> Result<(Segment, &str), String> {
    let end = input
        .find(|character: char| !(character.is_ascii_alphanumeric() || matches!(character, '_' | '-')))
        .unwrap_or(input.len());
    if end == 0 {
        return Err("Nom de champ JSONPath invalide ou syntaxe non supportée".into());
    }

    Ok((Segment::Key(input[..end].to_string()), &input[end..]))
}

fn parse_bracket(input: &str) -> Result<(Segment, &str), String> {
    if let Some(quote) = input.chars().next().filter(|character| matches!(character, '\'' | '"')) {
        let body = &input[1..];
        let end = body.find(quote).ok_or("Nom quoté non terminé")?;
        let remaining = body[end + 1..].strip_prefix(']').ok_or("Crochet fermant attendu")?;

        return Ok((Segment::Key(body[..end].to_string()), remaining));
    }

    let end = input.find(']').ok_or("Crochet fermant attendu")?;
    let digits = &input[..end];
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("Seuls les index entiers positifs sont supportés".into());
    }
    let index = digits.parse().map_err(|_| "Index trop grand")?;

    Ok((Segment::Index(index), &input[end + 1..]))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn assertion(path: &str, operator: AssertionOperator, value: Option<Value>) -> JsonAssertion {
        JsonAssertion {
            path: path.into(),
            operator,
            value,
        }
    }

    fn document() -> Value {
        json!({
            "data": [{"status": "ok", "count": 3}, {"status": "ko"}],
            "a b": 1,
            "a/b": 2,
            "ratio": 1.0,
            "empty": null
        })
    }

    #[test]
    fn supported_paths_are_accepted() {
        for path in [
            "$",
            "$.data[0].status",
            "$['data'][1]",
            "$[\"a b\"]",
            "",
            "/data/0",
            "/a~1b",
        ] {
            assert!(validate_path(path).is_ok(), "{path}");
        }
    }

    #[test]
    fn unsupported_paths_are_rejected() {
        for path in [
            "$..status",
            "$.data[*]",
            "$.data[?(@.a)]",
            "$.data[0:2]",
            "$.data[-1]",
            "$.",
            "$.a b",
            "$['a'",
            "data",
            "/a~2",
            "/a~",
            "$[99999999999999999999999]",
        ] {
            assert!(validate_path(path).is_err(), "{path}");
        }
    }

    #[test]
    fn json_path_and_pointer_resolve_the_same_value() {
        let expected = Some(json!("ok"));

        for path in ["$.data[0].status", "$['data'][0]['status']", "/data/0/status"] {
            assert_eq!(
                evaluate(
                    &document(),
                    &assertion(path, AssertionOperator::Equals, expected.clone())
                ),
                Ok(true),
                "{path}"
            );
        }
        assert_eq!(
            evaluate(
                &document(),
                &assertion("/a~1b", AssertionOperator::Equals, Some(json!(2)))
            ),
            Ok(true)
        );
        assert_eq!(
            evaluate(
                &document(),
                &assertion("$['a b']", AssertionOperator::Equals, Some(json!(1)))
            ),
            Ok(true)
        );
    }

    #[test]
    fn equality_is_typed() {
        let check = |path, value| evaluate(&document(), &assertion(path, AssertionOperator::Equals, Some(value)));

        assert_eq!(check("$['a b']", json!(1.0)), Ok(true));
        assert_eq!(check("$.ratio", json!(1)), Ok(true));
        assert_eq!(check("$['a b']", json!("1")), Ok(false));
        assert_eq!(check("$.empty", json!(null)), Ok(true));
        assert_eq!(
            evaluate(
                &document(),
                &assertion("$.data[0].status", AssertionOperator::NotEquals, Some(json!("ko")))
            ),
            Ok(true)
        );
    }

    #[test]
    fn comparisons_require_numbers() {
        use AssertionOperator::*;
        let check = |path, operator, value| evaluate(&document(), &assertion(path, operator, Some(value)));

        assert_eq!(check("$.data[0].count", GreaterThan, json!(2)), Ok(true));
        assert_eq!(check("$.data[0].count", GreaterOrEqual, json!(3)), Ok(true));
        assert_eq!(check("$.data[0].count", LessThan, json!(3)), Ok(false));
        assert_eq!(check("$.data[0].count", LessOrEqual, json!(3.0)), Ok(true));
        assert_eq!(check("$.data[0].status", GreaterThan, json!(1)), Ok(false));
        assert_eq!(check("$.data[0].count", GreaterThan, json!("1")), Ok(false));
    }

    #[test]
    fn missing_paths_follow_the_operator() {
        use AssertionOperator::*;
        let check = |operator| evaluate(&document(), &assertion("$.missing", operator, Some(json!(1))));

        assert_eq!(check(Exists), Ok(false));
        assert_eq!(check(NotExists), Ok(true));
        assert_eq!(check(Equals), Ok(false));
        assert_eq!(check(NotEquals), Ok(false));
        assert_eq!(check(GreaterThan), Ok(false));
        assert_eq!(evaluate(&document(), &assertion("$.empty", Exists, None)), Ok(true));
    }

    #[test]
    fn indeterminate_assertions_are_errors() {
        assert!(evaluate(&document(), &assertion("$.data", AssertionOperator::Equals, None)).is_err());
        assert!(evaluate(&document(), &assertion("$..data", AssertionOperator::Exists, None)).is_err());
    }
}
