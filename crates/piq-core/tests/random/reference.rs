//! A second engine, written from `spec/README.md`.
//!
//! It looks at every document, then filters, searches and sorts, then leaves out
//! rows that are not unique, and then applies the offset and the limit. It does the
//! same for the records of a custom resolver. It must stay simple enough to check
//! by reading, and must not use the real engine.

use crate::generate::Collection;
use crate::Row;
use regex::Regex;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::sync::LazyLock;

pub fn run(collection: &Collection, query: &Value) -> Vec<Row> {
    select(matching(documents(collection), query), query)
}

/// Returns every value of each file that the path pattern matches, in the order
/// of their paths.
pub fn documents(collection: &Collection) -> Vec<Row> {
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
    documents.sort_by(|a, b| compare_text(a["file.path"].as_str(), b["file.path"].as_str()));
    documents
}

/// Applies the scan, the filter, the search and the sort. Documents that tie
/// keep their order.
pub fn matching(mut documents: Vec<Row>, query: &Value) -> Vec<Row> {
    documents.retain(|document| {
        let scan = accepts(&query["scan"], &|name, c| {
            // Params are never null, so a scan for null places no constraint
            let is_null = c.is_null() || c.get("equals").is_some_and(Value::is_null);
            // The params of a record can be null, numbers, or have other accents
            let param = document.get(&format!("params.{name}"));
            let param = param.filter(|param| !param.is_null());
            let param = param.map(|param| json!(composed(&text(param))));
            is_null || matches(c, param.as_ref(), true)
        });
        let filter = accepts(&query["filter"], &|name, c| {
            matches(c, document.get(&format!("frontmatter.{name}")), false)
        });
        scan && filter && contains_search(document, &query["search"])
    });

    documents.sort_by(|a, b| {
        for key in query["sort"].as_array().unwrap() {
            let path = key["path"].as_str().unwrap();
            let order = compare(a.get(path), b.get(path), key["direction"] == "desc");
            if order.is_ne() {
                return order;
            }
        }
        Ordering::Equal
    });
    documents
}

/// Looks for every word and phrase in each value of a document. Any whitespace
/// counts as a single space, in the search and in the values. It does not count at
/// the ends of a phrase.
fn contains_search(document: &Row, search: &Value) -> bool {
    let Some(search) = search.as_str() else {
        return true;
    };
    let term = Regex::new(r#""([^"]*)"|([^\s"]+)"#).unwrap();
    let mut terms = term.captures_iter(search);
    terms.all(|found| {
        let word = found.get(1).or(found.get(2)).unwrap().as_str().trim();
        let test = json!({ "word": spaced(&json!(word)), "ignoreCase": true });
        document.iter().any(|(path, value)| {
            let namespace = path.split('.').next().unwrap();
            match namespace {
                "params" if value.is_null() => false,
                "params" => matches(&test, Some(&spaced(&json!(composed(&text(value))))), true),
                "frontmatter" | "body" => matches(&test, Some(&spaced(value)), false),
                _ => false,
            }
        })
    })
}

/// Replaces each run of whitespace in a text, or in the texts of a list, with a
/// single space.
fn spaced(value: &Value) -> Value {
    match value {
        Value::String(text) => json!(SPACES.replace_all(text, " ")),
        Value::Array(items) => items.iter().map(spaced).collect(),
        other => other.clone(),
    }
}

/// Keeps the first document for each combination of values in the unique fields.
fn unique(mut documents: Vec<Row>, query: &Value) -> Vec<Row> {
    let Some(paths) = query["limitBy"]["fields"]
        .as_array()
        .filter(|p| !p.is_empty())
    else {
        return documents;
    };
    let mut seen: Vec<Vec<Value>> = vec![];
    documents.retain(|document| {
        let values = paths.iter().map(|path| {
            // Null is the same as a missing field
            let value = document.get(path.as_str().unwrap());
            let mut value = value.cloned().unwrap_or(Value::Null);
            normalise(&mut value);
            value
        });
        let values = values.collect();
        let is_new = seen.iter().filter(|v| *v == &values).count()
            < query["limitBy"]["limit"].as_u64().unwrap() as usize;
        seen.push(values);
        is_new
    });
    documents
}

/// Leaves out rows that are not unique, applies the offset and the limit, and
/// selects.
pub fn select(documents: Vec<Row>, query: &Value) -> Vec<Row> {
    let mut documents = unique(documents, query);
    let offset = query["offset"].as_u64().unwrap_or(0);
    documents = documents.split_off(documents.len().min(usize::try_from(offset).unwrap()));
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

/// Puts accents in the form that params have. The random names, filters and
/// searches have no other accents that need this.
pub fn composed(text: &str) -> String {
    text.replace("n\u{303}", "ñ")
        .replace("N\u{303}", "Ñ")
        .replace("e\u{301}", "é")
}

/// Evaluates an object of fields or a group, with `test` for each field.
fn accepts(conditions: &Value, test: &dyn Fn(&str, &Value) -> bool) -> bool {
    if let Some(Value::Array(items)) = conditions.get("any") {
        return items.iter().any(|item| accepts(item, test));
    }
    if let Some(Value::Array(items)) = conditions.get("all") {
        return items.iter().all(|item| accepts(item, test));
    }
    let mut fields = conditions.as_object().unwrap().iter();
    fields.all(|(name, constraint)| test(name, constraint))
}

/// Tests a param or a field, which is `None` when the document lacks it.
fn matches(constraint: &Value, actual: Option<&Value>, is_param: bool) -> bool {
    if !constraint.is_object() {
        return matches(&json!({ "equals": constraint }), actual, is_param);
    }
    if let Some(inner) = constraint.get("not") {
        return !matches(inner, actual, is_param);
    }
    if let Some(expected) = constraint.get("exists") {
        let exists = actual.is_some_and(|value| *value != Value::Null && *value != json!([]));
        return *expected == json!(exists);
    }
    match actual {
        None => false,
        Some(Value::Array(items)) => items
            .iter()
            .any(|item| matches_one(constraint, item, is_param)),
        Some(value) => matches_one(constraint, value, is_param),
    }
}

/// Tests a value that is not a list, or an item of a list.
fn matches_one(constraint: &Value, actual: &Value, is_param: bool) -> bool {
    if actual.is_object() || actual.is_array() {
        return false;
    }
    let fold = |text: &str| {
        let text = if is_param {
            composed(text)
        } else {
            text.to_owned()
        };
        match constraint.get("ignoreCase") {
            Some(Value::Bool(true)) => text.to_lowercase(),
            _ => text,
        }
    };
    let equals = |expected: &Value| match (expected, actual) {
        (Value::Null, _) if is_param => false,
        (Value::Number(a), Value::String(b)) if is_param => a.to_string() == *b,
        (Value::String(a), Value::String(b)) => fold(a) == fold(b),
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (a, b) => a == b,
    };
    if let Some(expected) = constraint.get("equals") {
        return equals(expected);
    }
    if let Some(values) = constraint.get("in") {
        return values.as_array().unwrap().iter().any(equals);
    }
    if let Some(text) = constraint.get("contains") {
        let text = fold(text.as_str().unwrap());
        return actual.as_str().is_some_and(|s| fold(s).contains(&text));
    }
    if let Some(word) = constraint.get("word") {
        let word = fold(word.as_str().unwrap());
        return actual.as_str().is_some_and(|s| has_word(&fold(s), &word));
    }
    let within = |name: &str, accepts: fn(Ordering) -> bool| {
        let Some(bound) = constraint.get(name) else {
            return true;
        };
        let order = match (actual, bound) {
            (Value::String(a), Value::String(b)) => Some(compare_text(Some(a), Some(b))),
            (Value::String(a), Value::Number(b)) if is_param => {
                number(a).and_then(|a| a.partial_cmp(&b.as_f64().unwrap()))
            }
            (Value::Number(a), Value::Number(b)) => a.as_f64().partial_cmp(&b.as_f64()),
            _ => None,
        };
        order.is_some_and(accepts)
    };
    within("gt", Ordering::is_gt)
        && within("gte", Ordering::is_ge)
        && within("lt", Ordering::is_lt)
        && within("lte", Ordering::is_le)
}

static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\p{L}\p{N}]$").unwrap());
static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\p{M}$").unwrap());
static NO_SPACES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[\p{scx=Han}\p{scx=Hiragana}\p{scx=Katakana}\p{scx=Thai}]$").unwrap()
});

/// Looks for a word at every position of the text.
fn has_word(text: &str, word: &str) -> bool {
    let text: Vec<String> = text.chars().map(String::from).collect();
    let length = word.chars().count();
    let is_boundary = |at: usize| {
        if at == 0 || at == text.len() {
            return true;
        }
        // A mark counts as the character that it belongs to
        let base = |at: usize| (0..=at).rev().map(|i| &text[i]).find(|c| !MARK.is_match(c));
        let (Some(before), Some(after)) = (base(at - 1), base(at)) else {
            return true;
        };
        let sides = [before, after];
        !sides.iter().all(|c| LETTER.is_match(c)) || sides.iter().any(|c| NO_SPACES.is_match(c))
    };
    (0..text.len()).any(|start| {
        let end = start + length;
        end <= text.len()
            && text[start..end].concat() == word
            && is_boundary(start)
            && is_boundary(end)
    })
}

/// Reads a param as a number. Covers the forms that the random names use.
fn number(text: &str) -> Option<f64> {
    if let Some(digits) = text.strip_prefix("0x") {
        return u32::from_str_radix(digits, 16).ok().map(f64::from);
    }
    let decimal = Regex::new(r"^[0-9]+(\.[0-9]*)?(e[0-9]+)?$").unwrap();
    decimal.is_match(text).then(|| text.parse().unwrap())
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
