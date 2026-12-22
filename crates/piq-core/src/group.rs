//! Identifies rows by their values in the group fields of a query.

use crate::value::write_json_list;
use crate::Value;
use std::borrow::Borrow;
use std::collections::HashMap;

pub fn admit(counts: &mut HashMap<String, usize>, key: String, limit: usize) -> bool {
    let count = counts.entry(key).or_default();
    if *count >= limit {
        return false;
    }
    *count += 1;
    true
}

/// Returns text that is the same for two rows only when all of their values are
/// equal. A missing value is the same as null.
pub fn group_key(values: impl Iterator<Item = Option<impl Borrow<Value>>>) -> String {
    let mut key = String::new();
    write_group_key(&mut key, values);
    key
}

pub fn write_group_key(key: &mut String, values: impl Iterator<Item = Option<impl Borrow<Value>>>) {
    key.clear();
    write_json_list(key, None, ['[', ']'], values, |value, out, _| match value {
        Some(value) => value.borrow().write_identity(out),
        None => Value::Null.write_identity(out),
    });
}

#[cfg(test)]
mod tests {
    use super::group_key;
    use crate::Value;

    #[test]
    fn only_equal_values_have_the_same_key() {
        let key = |json: &str| {
            let values: Vec<Value> = serde_json::from_str(json).unwrap();
            group_key(values.iter().map(Some))
        };
        assert_eq!(group_key([None::<Value>].into_iter()), key("[null]"));
        assert_eq!(key("[0, 10]"), key("[-0.0, 1e1]"));
        let object = r#"[{ "a": [{ "b": 1, "c": 2 }], "d": 3 }]"#;
        assert_eq!(
            key(object),
            key(r#"[{ "d": 3, "a": [{ "c": 2, "b": 1 }] }]"#)
        );

        let different = [
            "[null]",
            r#"["null"]"#,
            r#"[""]"#,
            "[[]]",
            "[[null]]",
            "[{}]",
            r#"[{ "a": null }]"#,
            "[1]",
            r#"["1"]"#,
            "[[1]]",
            "[true]",
            r#"["true"]"#,
            r#"["é"]"#,
            "[\"e\u{301}\"]",
            r#"["a", "b"]"#,
            r#"["b", "a"]"#,
            r#"["a,b"]"#,
            r#"[["a", "b"]]"#,
            r#"[["b", "a"]]"#,
            r#"["a\",\"b"]"#,
        ];
        for (i, a) in different.iter().enumerate() {
            for b in &different[..i] {
                assert_ne!(key(a), key(b), "{a} {b}");
            }
        }
    }
}
