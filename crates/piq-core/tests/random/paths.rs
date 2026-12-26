//! Compare directory pruning with matching the full path of every file.

use super::{config, run, Row};
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::select;
use regex::Regex;
use serde_json::json;
use std::collections::BTreeSet;
use std::fs;

// Literal prefix, param expression and a name that matches the expression.
const PARTS: &[(&str, &str, &str)] = &[
    ("", "", "a"),
    ("", ".+", "b"),
    ("", ".+?", "c"),
    ("", "[a-z/]+", "d"),
    ("", "[^/]+", "e"),
    ("v", "[0-9]*", ""),
    ("v", "[0-9]+", "12"),
    ("post-", "", "x"),
];

proptest! {
    #![proptest_config(config(150))]

    #[test]
    fn scans_keep_every_matching_path(
        parts in vec((select(PARTS), any::<bool>(), 0..3u8), 1..=4),
        choice in any::<usize>(),
        threads in 1..=4usize,
    ) {
        let mut pattern = String::new();
        let mut expression = String::from("^");
        let mut folders = vec![String::new()];
        for (i, &((prefix, re, name), optional, _)) in parts.iter().enumerate() {
            let param = if re.is_empty() { format!("{{p{i}}}") } else { format!("{{p{i}:{re}}}") };
            let part = format!("{prefix}{param}/");
            let capture = if re.is_empty() { "[^/]+?" } else { re };
            let full = format!("{prefix}(?<p{i}>{capture})/");
            if optional {
                pattern.push_str(&format!("<{part}>"));
                expression.push_str(&format!("(?:{full}|)"));
            } else {
                pattern.push_str(&part);
                expression.push_str(&full);
            }
            // Include missing mandatory folders too. A different capture may
            // span more than one directory or satisfy the same name.
            for j in 0..folders.len() {
                folders.push(format!("{}{prefix}{name}/", folders[j]));
            }
        }
        pattern.push_str("{slug}.md");
        expression.push_str(r"(?<slug>[^/]+?)\.md$");
        let matcher = Regex::new(&expression).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut rows = vec![];
        let paths: BTreeSet<_> = folders.iter().map(|f| format!("{f}post.md")).collect();
        for path in paths {
            let file = dir.path().join(&path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
            if let Some(captures) = matcher.captures(&path) {
                let mut row = Row::new();
                for key in matcher.capture_names().flatten() {
                    if let Some(value) = captures.name(key) {
                        row.insert(format!("params.{key}"), json!(value.as_str()));
                    }
                }
                row.insert("file.path".into(), json!(path));
                rows.push(row);
            }
        }
        let mut query = json!({"select": ["params.*", "file.path"]});
        let all = run(dir.path(), &pattern, &query, threads).unwrap();
        prop_assert_eq!(&all, &rows, "pattern {}", pattern);

        // Choose constraints from an actual match so the scan always keeps a row.
        let target = rows[choice % rows.len()].clone();
        for (i, &(_, _, scan)) in parts.iter().enumerate() {
            let key = format!("p{i}");
            let field = format!("params.{key}");
            match (scan, target.get(&field)) {
                (0, _) => continue,
                (1, Some(value)) => {
                    query["scan"][key] = value.clone();
                    rows.retain(|row| row.get(&field) == Some(value));
                }
                (_, value) => {
                    query["scan"][key] = json!({"exists": value.is_some()});
                    rows.retain(|row| row.contains_key(&field) == value.is_some());
                }
            }
        }
        let actual = run(dir.path(), &pattern, &query, threads).unwrap();
        prop_assert_eq!(actual, rows, "pattern {}, query {}", pattern, query);
    }
}
