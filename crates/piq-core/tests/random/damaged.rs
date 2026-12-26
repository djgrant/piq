//! Checks for crashes and inconsistent results on damaged inputs.
//!
//! The engine runs inside the process of the application that uses it, so a
//! crash would end the application.

use crate::{config, frontmatter};
use piq_core::{parse_body, parse_frontmatter, BodyPart, Collection, Plan, Query};
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use serde_json::{json, Value};
use std::path::Path;

/// Pieces of syntax, which reach more code than random characters do.
const PIECES: &[&str] = &[
    "---", "\n", "\r", "\r\n", ":", " ", "a", "a: ", "- ", "  ", "[", "]", ",", "\"", "'", "|",
    "#", "`", "```", "*", "**", "_", "!", "(", ")", "<", ">", "{", "}", "/", ".", ".md", "\\",
    "1e999", "0x", "\u{feff}", "\u{2028}", "é", "🎉", "\0",
];

fn text() -> impl Strategy<Value = String> {
    let repeats = prop_oneof![
        40 => 1usize..4,
        1 => Just(50_000),
    ];
    let piece = (select(PIECES), repeats).prop_map(|(piece, n)| piece.repeat(n));
    vec(prop_oneof![9 => piece, 1 => any::<String>()], 0..25).prop_map(|parts| parts.concat())
}

/// Bytes that often start like a document, but may not be valid UTF-8.
fn file() -> impl Strategy<Value = Vec<u8>> {
    let start = select(&["", "---\n", "---\na: ", "\u{feff}---\r\n"][..]);
    (start, text(), vec(any::<u8>(), 0..4), text()).prop_map(|(start, a, bytes, b)| {
        [start.as_bytes(), a.as_bytes(), &bytes, b.as_bytes()].concat()
    })
}

fn every_value(sort: &str, limit: Option<usize>, search: Option<&str>) -> Query {
    let mut query = json!({
        "select": ["params.*", "frontmatter.*", "frontmatter.a", "body.*", "file.path"],
        "sort": [{ "path": sort }],
        "limit": limit,
    });
    if let Some(search) = search {
        query["search"] = json!(search);
    }
    serde_json::from_value(query).unwrap()
}

proptest! {
    #![proptest_config(config(500))]

    #[test]
    fn selecting_a_field_agrees_with_reading_all_fields(
        pieces in vec(select(frontmatter::PIECES), 0..=40),
    ) {
        frontmatter::check_selection(&pieces.concat());
    }

    #[test]
    fn a_key_can_start_with_three_dashes(
        newline in select(&["\n", "\r\n"][..]),
        space in "[ \t]{0,80}",
        suffix in "[-a-z0-9é]{1,12}",
    ) {
        frontmatter::check_fence(newline, &space, &format!("---{suffix}"));
    }

    #[test]
    fn parsers_accept_any_text(text in text()) {
        if let Ok(Some(fields)) = parse_frontmatter(&text) {
            prop_assert!(serde_json::from_str::<Value>(&fields.to_json()).is_ok());
        }
        let nested = parse_frontmatter(&format!("---\na: {text}\n---\n"));
        prop_assert!(nested.is_ok() || text.contains("---"));
        parse_body(&text, &BodyPart::ALL).to_json();
    }

    #[test]
    fn queries_accept_any_files(
        files in vec(file(), 1..5),
        sort in select(&["frontmatter.a", "body.raw", "params.slug"][..]),
        limit in proptest::option::of(0usize..4),
        search in proptest::option::of(select(&["a", "\"a: \"", "é *"][..])),
    ) {
        let dir = tempfile::tempdir().unwrap();
        for (i, contents) in files.iter().enumerate() {
            std::fs::write(dir.path().join(format!("{i}.md")), contents).unwrap();
        }
        let mut collection = Collection::new(dir.path().to_str().unwrap(), "{slug}.md");
        collection.body = BodyPart::ALL.into();
        let plan = Plan::new(Path::new("/"), &collection, &every_value(sort, limit, search)).unwrap();
        match plan.run() {
            Ok(rows) => prop_assert!(serde_json::from_str::<Value>(&rows.to_json_documents()).is_ok()),
            // A damaged file is an error that names the file
            Err(error) => prop_assert!(error.file.is_some(), "{}", error.message),
        }
    }

    #[test]
    fn collections_accept_any_pattern(
        pattern in vec(
            select(&["{a}", "{b:.+}", "{c:(x|y)}", "{d:[}", "{", "}", "<", ">", "/", "-", ".md", "é", ":"][..]),
            0..7,
        ),
    ) {
        let dir = tempfile::tempdir().unwrap();
        for name in ["x.md", "x-y.md", "é.md"] {
            std::fs::write(dir.path().join(name), "---\na: 1\n---\n").unwrap();
        }
        std::fs::create_dir(dir.path().join("x")).unwrap();
        std::fs::write(dir.path().join("x/y.md"), "---\na: 1\n---\n").unwrap();
        let pattern = pattern.concat();
        let collection = Collection::new(dir.path().to_str().unwrap(), pattern);
        if let Ok(plan) = Plan::new(Path::new("/"), &collection, &every_value("params.a", Some(2), Some("a"))) {
            let _ = plan.run();
        }
    }
}
