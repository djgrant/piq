//! Tells which rows have the same values in the unique fields of a query.

use crate::value::write_json_list;
use crate::Value;
use std::borrow::Borrow;

/// Returns text that is the same for two rows when all of their values are the
/// same. A value that is missing is the same as null.
pub fn unique_key(values: impl Iterator<Item = Option<impl Borrow<Value>>>) -> String {
    let mut key = String::new();
    write_json_list(
        &mut key,
        None,
        ['[', ']'],
        values,
        |value, out, _| match value {
            Some(value) => value.borrow().write_identity(out),
            None => Value::Null.write_identity(out),
        },
    );
    key
}

#[cfg(test)]
mod tests {
    use super::unique_key;
    use crate::Value;

    #[test]
    fn only_equal_values_have_the_same_key() {
        let key = |json: &str| {
            let values: Vec<Value> = serde_json::from_str(json).unwrap();
            unique_key(values.iter().map(Some))
        };
        assert_eq!(unique_key([None::<Value>].into_iter()), key("[null]"));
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
