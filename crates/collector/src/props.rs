use std::collections::BTreeMap;

use serde_json::{Map, Value};

const MAX_PROPS: usize = 20;
const MAX_KEY_LEN: usize = 40;
const MAX_VALUE_LEN: usize = 200;

pub(crate) fn sanitize(raw: Map<String, Value>) -> BTreeMap<String, String> {
    raw.into_iter()
        .filter(|(key, _)| valid_key(key))
        .filter_map(|(key, value)| Some((key, stringify(value)?)))
        .take(MAX_PROPS)
        .collect()
}

fn valid_key(key: &str) -> bool {
    (1..=MAX_KEY_LEN).contains(&key.len()) && key.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn stringify(value: Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.trim().chars().take(MAX_VALUE_LEN).collect(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        _ => return None,
    };
    (!text.is_empty() && !looks_like_email(&text)).then_some(text)
}

fn looks_like_email(text: &str) -> bool {
    text.split_whitespace().any(|token| {
        token
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && domain.contains('.'))
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn sanitize_json(value: Value) -> BTreeMap<String, String> {
        sanitize(value.as_object().unwrap().clone())
    }

    #[test]
    fn converts_scalars_and_drops_other_types() {
        let props = sanitize_json(json!({
            "plan": "  pro ", "seats": 5, "trial": true,
            "nothing": null, "nested": {"a": 1}, "list": [1],
        }));
        assert_eq!(props.len(), 3);
        assert_eq!(props["plan"], "pro");
        assert_eq!(props["seats"], "5");
        assert_eq!(props["trial"], "true");
    }

    #[test]
    fn drops_email_like_values_and_invalid_keys() {
        let props = sanitize_json(json!({
            "contact": "jane@example.com",
            "note": "write to jane@example.com please",
            "handle": "@jane",
            "bad-key": "x",
            "": "x",
            "ok_key": "fine",
        }));
        assert_eq!(
            props.keys().map(String::as_str).collect::<Vec<_>>(),
            ["handle", "ok_key"]
        );
    }

    #[test]
    fn enforces_count_and_length_limits() {
        let many: Map<String, Value> = (0..30).map(|i| (format!("k{i:02}"), json!("v"))).collect();
        assert_eq!(sanitize(many).len(), MAX_PROPS);

        let props = sanitize_json(json!({
            "long": "x".repeat(500),
            "k".repeat(41): "v",
        }));
        assert_eq!(props["long"].chars().count(), MAX_VALUE_LEN);
        assert_eq!(props.len(), 1);
    }
}
