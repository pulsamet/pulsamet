use std::collections::HashMap;

use serde_json::{Map, Value};

/// Enregistrement Kuma aux clés normalisées : `retryInterval` (export JSON) et
/// `retry_interval` (colonne SQLite) deviennent la même clé `retryinterval`.
#[derive(Debug, Default)]
pub(crate) struct Record(HashMap<String, Value>);

fn canonical(key: &str) -> String {
    key.chars().filter(|c| *c != '_').flat_map(char::to_lowercase).collect()
}

impl Record {
    pub fn from_object(object: &Map<String, Value>) -> Self {
        Self(
            object
                .iter()
                .map(|(key, value)| (canonical(key), value.clone()))
                .collect(),
        )
    }

    pub fn insert(&mut self, key: &str, value: Value) {
        self.0.insert(canonical(key), value);
    }

    fn get(&self, keys: &[&str]) -> Option<&Value> {
        keys.iter()
            .filter_map(|key| self.0.get(*key))
            .find(|value| !value.is_null())
    }

    /// Texte tel quel (espaces conservés, utile pour les mots de passe), `None` si vide.
    pub fn raw_str(&self, key: &str) -> Option<String> {
        match self.get(&[key])? {
            Value::String(text) if !text.is_empty() => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        }
    }

    pub fn str(&self, key: &str) -> Option<String> {
        self.raw_str(key)
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty())
    }

    pub fn f64(&self, key: &str) -> Option<f64> {
        match self.get(&[key])? {
            Value::Number(number) => number.as_f64(),
            Value::String(text) => text.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn i64(&self, key: &str) -> Option<i64> {
        match self.get(&[key])? {
            Value::Number(number) => number.as_i64().or_else(|| number.as_f64().map(|f| f as i64)),
            Value::String(text) => text.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn bool(&self, key: &str) -> Option<bool> {
        match self.get(&[key])? {
            Value::Bool(flag) => Some(*flag),
            Value::Number(number) => number.as_f64().map(|n| n != 0.0),
            Value::String(text) => match text.trim() {
                "1" | "true" => Some(true),
                "0" | "false" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    /// Valeur JSON : les chaînes sont décodées (Kuma stocke du JSON dans des colonnes texte).
    /// `Ok(None)` si le champ est absent ou vide, `Err` s'il est présent mais illisible.
    pub fn json(&self, keys: &[&str]) -> Result<Option<Value>, serde_json::Error> {
        match self.get(keys) {
            None => Ok(None),
            Some(Value::String(text)) if text.trim().is_empty() => Ok(None),
            Some(Value::String(text)) => serde_json::from_str(text).map(Some),
            Some(other) => Ok(Some(other.clone())),
        }
    }
}
