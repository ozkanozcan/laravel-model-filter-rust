use std::fmt;

use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_json::Value;

/// The input of a filter: ordered `key => value` pairs, like the request's query string.
///
/// The order is the order the keys were added in, and filter methods run in that order. Build it from a JSON object,
/// from pairs, or with [`Input::with`]:
///
/// ```
/// use laravel_model_filter::Input;
/// use serde_json::json;
///
/// let from_json = Input::from(json!({ "name": "Ada", "company_id": 7 }));
/// let from_pairs = Input::from_iter([("name", "Ada")]);
/// let built = Input::new().with("name", "Ada").with("company_id", 7);
///
/// assert_eq!(from_json, built);
/// assert_eq!(from_pairs.get("name"), Some(&json!("Ada")));
/// ```
#[derive(Clone, Default, PartialEq)]
pub struct Input {
    entries: Vec<(String, Value)>,
}

impl Input {
    /// An empty input.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add or replace a value and return the input (builder style).
    #[must_use]
    pub fn with(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.insert(key, value);
        self
    }

    /// Add a value, or replace the value of an existing key in place.
    pub fn insert(&mut self, key: impl Into<String>, value: impl Into<Value>) {
        let key = key.into();
        let value = value.into();

        match self.entries.iter_mut().find(|(existing, _)| *existing == key) {
            Some((_, slot)) => *slot = value,
            None => self.entries.push((key, value)),
        }
    }

    /// Add every pair of `other`. The counterpart of `push($array)` in the PHP package.
    pub fn merge(&mut self, other: Input) {
        for (key, value) in other.entries {
            self.insert(key, value);
        }
    }

    /// The value of `key`.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries
            .iter()
            .find(|(existing, _)| existing == key)
            .map(|(_, value)| value)
    }

    /// The value of `key`, or `default` when the key is missing. The counterpart of `input($key, $default)`.
    #[must_use]
    pub fn get_or<'a>(&'a self, key: &str, default: &'a Value) -> &'a Value {
        self.get(key).unwrap_or(default)
    }

    /// Whether the key is present.
    #[must_use]
    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    /// The pairs in order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.entries.iter().map(|(key, value)| (key.as_str(), value))
    }

    /// The keys in order.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.entries.iter().map(|(key, _)| key.as_str())
    }

    /// The number of pairs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there are no pairs.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Keep the pairs `keep` accepts.
    #[must_use]
    pub fn retain(mut self, mut keep: impl FnMut(&str, &Value) -> bool) -> Self {
        self.entries.retain(|(key, value)| keep(key, value));
        self
    }

    /// The input as the flat `key=value` pairs of a query string, the way PHP's `http_build_query` flattens it:
    /// lists become `key[0]`, `key[1]`, objects `key[name]`, booleans `1` and `0`, `null` is skipped.
    ///
    /// Paginators take these to keep the filters in their page links.
    #[must_use]
    pub fn to_query_pairs(&self) -> Vec<(String, String)> {
        let mut pairs = Vec::new();

        for (key, value) in &self.entries {
            flatten(key, value, &mut pairs);
        }

        pairs
    }
}

fn flatten(prefix: &str, value: &Value, pairs: &mut Vec<(String, String)>) {
    match value {
        Value::Null => {}
        Value::Bool(flag) => pairs.push((prefix.to_owned(), if *flag { "1" } else { "0" }.to_owned())),
        Value::Number(number) => pairs.push((prefix.to_owned(), number.to_string())),
        Value::String(text) => pairs.push((prefix.to_owned(), text.clone())),
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                flatten(&format!("{prefix}[{index}]"), item, pairs);
            }
        }
        Value::Object(map) => {
            for (name, item) in map {
                flatten(&format!("{prefix}[{name}]"), item, pairs);
            }
        }
    }
}

impl fmt::Debug for Input {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_map()
            .entries(self.entries.iter().map(|(key, value)| (key, value)))
            .finish()
    }
}

impl Serialize for Input {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.entries.len()))?;

        for (key, value) in &self.entries {
            map.serialize_entry(key, value)?;
        }

        map.end()
    }
}

impl From<Value> for Input {
    /// A JSON object becomes its pairs in key order; any other value gives an empty input.
    fn from(value: Value) -> Self {
        match value {
            Value::Object(map) => map.into_iter().collect(),
            _ => Self::default(),
        }
    }
}

impl<K: Into<String>, V: Into<Value>> FromIterator<(K, V)> for Input {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(pairs: I) -> Self {
        let mut input = Self::default();

        for (key, value) in pairs {
            input.insert(key, value);
        }

        input
    }
}

impl<K: Into<String>, V: Into<Value>, const N: usize> From<[(K, V); N]> for Input {
    fn from(pairs: [(K, V); N]) -> Self {
        pairs.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn insert_replaces_in_place_and_keeps_order() {
        let mut input = Input::new().with("a", 1).with("b", 2);

        input.insert("a", 3);

        assert_eq!(input.keys().collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(input.get("a"), Some(&json!(3)));
    }

    #[test]
    fn query_pairs_flatten_like_http_build_query() {
        let input = Input::from(json!({
            "name": "Ada Lovelace",
            "tags": ["a", "b"],
            "range": { "from": 1, "to": 5 },
            "active": true,
            "gone": null
        }));

        let pairs = input.to_query_pairs();
        let keys: Vec<&str> = pairs.iter().map(|(key, _)| key.as_str()).collect();

        assert!(keys.contains(&"name"));
        assert!(keys.contains(&"tags[0]"));
        assert!(keys.contains(&"tags[1]"));
        assert!(keys.contains(&"range[from]"));
        assert!(keys.contains(&"range[to]"));
        assert!(pairs.contains(&("active".to_owned(), "1".to_owned())));
        assert!(!keys.contains(&"gone"));
    }

    #[test]
    fn a_json_object_keeps_its_pairs_and_other_json_is_empty() {
        assert_eq!(Input::from(json!({ "a": 1 })).len(), 1);
        assert!(Input::from(json!([1, 2])).is_empty());
    }

    #[test]
    fn serializes_as_a_map() {
        let input = Input::new().with("a", 1).with("b", "x");

        assert_eq!(serde_json::to_value(&input).ok(), Some(json!({ "a": 1, "b": "x" })));
    }
}
