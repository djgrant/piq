//! A second engine, written from `spec/README.md`.
//!
//! It looks at every document, and then filters, sorts and limits. It must
//! stay simple enough to check by reading, and must not use the real engine.

use crate::generate::Collection;
use crate::Row;
use regex::Regex;
use serde_json::{json, Value};
use std::cmp::Ordering;

pub fn run(collection: &Collection, query: &Value) -> Vec<Row> {
    let regex = Regex::new(collection.template.regex).unwrap();
    let mut documents: Vec<Row> = vec![];
    for document in &collection.documents {
        let path = composed(&document.path);
        let hidden = document.path.split('/').any(|name| name.starts_with('.'));
        let Some(found) = regex.captures(&path).filter(|_| !hidden) else {
            continue;
        };
        let mut values = Row::new();
        for name in collection.template.params {
            if let Some(value) = found.name(name) {
                values.insert(format!("params.{name}"), json!(value.as_str()));
            }
        }
        for (name, value) in document.frontmatter() {
            values.insert(format!("frontmatter.{name}"), value);
        }
        values.insert("file.path".into(), json!(document.path));
        values.insert("body.raw".into(), json!(document.body));
        documents.push(values);
    }

    documents.retain(|document| {
        let scan = query["scan"].as_object().unwrap().iter().all(|(name, c)| {
            let c = scan_constraint(c);
            c.is_null() || matches(&c, document.get(&format!("params.{name}")))
        });
        let filter = query["filter"].as_object().unwrap();
        scan && filter
            .iter()
            .all(|(name, c)| matches(c, document.get(&format!("frontmatter.{name}"))))
    });

    documents.sort_by(|a, b| {
        for key in query["sort"].as_array().unwrap() {
            let path = key["path"].as_str().unwrap();
            let order = compare(a.get(path), b.get(path), key["direction"] == "desc");
            if order.is_ne() {
                return order;
            }
        }
        compare_text(a["file.path"].as_str(), b["file.path"].as_str())
    });
    let limit = query["limit"].as_u64().unwrap_or(u64::MAX);
    documents.truncate(usize::try_from(limit).unwrap());

    let selected = |path: &str| {
        query["select"].as_array().unwrap().iter().any(|select| {
            let select = select.as_str().unwrap();
            select == path
                || select
                    .strip_suffix('*')
                    .is_some_and(|namespace| path.starts_with(namespace))
        })
    };
    for document in &mut documents {
        document.retain(|path, _| selected(path));
        document.values_mut().for_each(normalise);
    }
    documents
}

/// Makes `1` and `1.0` equal, as JSON does not distinguish them.
pub fn normalise(value: &mut Value) {
    match value {
        Value::Number(n) => *value = json!(n.as_f64()),
        Value::Array(items) => items.iter_mut().for_each(normalise),
        Value::Object(fields) => fields.values_mut().for_each(normalise),
        _ => {}
    }
}

/// Puts accents in the form that params have. No other name needs this.
fn composed(text: &str) -> String {
    text.replace("n\u{303}", "ñ")
}

/// Params are strings, so a scan compares its value as a string. Returns null
/// for a scan of null, which places no constraint.
fn scan_constraint(constraint: &Value) -> Value {
    let text = |value: &Value| match value {
        Value::Number(n) => json!(n.to_string()),
        Value::String(text) => json!(composed(text)),
        other => other.clone(),
    };
    match constraint.get("equals") {
        Some(Value::Null) => Value::Null,
        Some(value) => json!({ "equals": text(value), "ignoreCase": constraint["ignoreCase"] }),
        None if constraint.is_object() => {
            json!({ "contains": text(&constraint["contains"]), "ignoreCase": constraint["ignoreCase"] })
        }
        None => text(constraint),
    }
}

fn matches(constraint: &Value, actual: Option<&Value>) -> bool {
    let Some(actual) = actual else { return false };
    let fold = |text: &str| match constraint.get("ignoreCase") {
        Some(Value::Bool(true)) => text.to_lowercase(),
        _ => text.to_owned(),
    };
    if let Some(text) = constraint.get("contains") {
        let contains = |value: &Value| {
            value
                .as_str()
                .is_some_and(|s| fold(s).contains(&fold(text.as_str().unwrap())))
        };
        return match actual {
            Value::Array(items) => items.iter().any(contains),
            value => contains(value),
        };
    }
    match (constraint.get("equals").unwrap_or(constraint), actual) {
        (Value::String(a), Value::String(b)) => fold(a) == fold(b),
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (_, Value::Array(_) | Value::Object(_)) => false,
        (a, b) => a == b,
    }
}

fn compare(a: Option<&Value>, b: Option<&Value>, descending: bool) -> Ordering {
    let present = |value: &&Value| !value.is_null();
    let order = match (a.filter(present), b.filter(present)) {
        (None, None) => return Ordering::Equal,
        (None, _) => return Ordering::Greater,
        (_, None) => return Ordering::Less,
        (Some(Value::Number(a)), Some(Value::Number(b))) => {
            a.as_f64().partial_cmp(&b.as_f64()).unwrap()
        }
        (Some(Value::Number(_)), _) => Ordering::Less,
        (_, Some(Value::Number(_))) => Ordering::Greater,
        (Some(a), Some(b)) => compare_text(Some(&text(a)), Some(&text(b))),
    };
    if descending {
        order.reverse()
    } else {
        order
    }
}

fn compare_text(a: Option<&str>, b: Option<&str>) -> Ordering {
    let units = |s: Option<&str>| s.unwrap().encode_utf16().collect::<Vec<_>>();
    units(a).cmp(&units(b))
}

/// Formats a value as JavaScript's `String` does.
fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) if n.as_f64() == Some(1e21) => "1e+21".into(),
        Value::Number(n) => n.as_f64().unwrap().to_string(),
        Value::Array(items) => {
            let items = items.iter().map(|item| match item {
                Value::Null => String::new(),
                item => text(item),
            });
            items.collect::<Vec<_>>().join(",")
        }
        Value::Object(_) => "[object Object]".into(),
        other => other.to_string(),
    }
}
