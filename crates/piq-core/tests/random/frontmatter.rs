//! The random tests and libFuzzer check the same properties.

use piq_core::{parse_body, parse_frontmatter, BodyPart, Collection, Keys, Plan, Query, Value};

pub const PIECES: &[&str] = &[
    "a: ",
    "a:",
    "b: ",
    "true",
    "~",
    "2",
    "?",
    "? a",
    ": ",
    "\n",
    "\r\n",
    "\n  ",
    "\n- ",
    "- ",
    "# ",
    "é",
    "e\u{301}",
    "👩🏽‍💻",
    " ",
    "\t",
    "|",
    ">-",
    "'",
    "\"",
    "\\",
    "[",
    "]",
    "{",
    "}",
    ",",
];

pub fn check_selection(damage: &str) {
    // A second occurrence matters when the parser discarded the first.
    let file = format!("---\na: {damage}\na: end\n---\n");
    let Some(Value::Object(fields)) = parse_frontmatter(&file).unwrap() else {
        panic!("missing frontmatter in {file:?}");
    };
    let expected = fields
        .iter()
        .find(|(k, _)| k == "a")
        .map(|(_, v)| v.to_json());

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("one.md"), &file).unwrap();
    let collection = Collection::new(".", "{id}.md");
    let query = Query::select(["frontmatter.a"]);
    let plan = Plan::new(dir.path(), &collection, &query)
        .unwrap()
        .threads(1);
    let rows = plan.run().unwrap();
    assert_eq!(rows.len(), 1, "{file:?}");
    let row = rows.entries(Keys::Path).next().unwrap();
    let [(key, value)] = row.as_slice() else {
        panic!("expected one field in {row:?} for {file:?}");
    };
    assert_eq!(key, "frontmatter.a");
    assert_eq!(value.map(Value::to_json), expected, "{file:?}");
}

pub fn check_fence(newline: &str, space: &str, key: &str) {
    let yaml = format!("{key}: yes{newline}id: 1");
    let file = format!("---{space}{newline}{yaml}{newline}---{space}{newline}body");
    let expected = Value::Object(vec![
        (key.into(), Value::String("yes".into())),
        ("id".into(), Value::Number(1.0)),
    ]);
    assert_eq!(
        parse_frontmatter(&file).unwrap(),
        Some(expected),
        "{file:?}"
    );
    let body = Value::Object(vec![("raw".into(), Value::String("body".into()))]);
    assert_eq!(parse_body(&file, &[BodyPart::Raw]), body, "{file:?}");
}
