//! Limits how many files a query may list, open and read.
//!
//! A lost shortcut does not change any rows, so the other tests would not
//! notice it. Counts are the same on every machine, unlike times.

use piq_core::{BodyPart, Collection, Plan, Query, Stats};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

const YEARS: usize = 5;
const FILES_PER_YEAR: usize = 200;
const ALL: usize = YEARS * FILES_PER_YEAR;
const BODY: usize = 100_000;
/// The engine reads files in batches, and the first has this many.
const FIRST_BATCH: usize = 16;
/// How much the engine reads of a file at first.
const FIRST_READ: usize = 8192;

/// Creates `2020/000.md` and so on. One file in ten has the kind `invoice`.
fn archive() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let body = "x".repeat(BODY);
    for year in 0..YEARS {
        let folder = dir.path().join((2020 + year).to_string());
        fs::create_dir(&folder).unwrap();
        for file in 0..FILES_PER_YEAR {
            let kind = if file % 10 == 0 { "invoice" } else { "letter" };
            let text = format!("---\nkind: {kind}\nn: {file}\n---\n{body}");
            fs::write(folder.join(format!("{file:03}.md")), text).unwrap();
        }
    }
    dir
}

fn run(dir: &TempDir, query: Value) -> (usize, Stats) {
    let mut collection = Collection::new(dir.path().to_str().unwrap(), "{year}/{id}.md");
    collection.body = vec![BodyPart::Raw];
    let query: Query = serde_json::from_value(query).unwrap();
    let plan = Plan::new(Path::new("/"), &collection, &query).unwrap();
    let (rows, stats) = plan.run_with_stats().unwrap();
    (rows.len(), stats)
}

#[test]
fn queries_do_no_more_work_than_they_need() {
    let dir = archive();
    let latest = json!([{ "path": "params.year", "direction": "desc" }]);

    // Values from the path do not open files
    let query = json!({ "select": ["params.id", "file.path"], "sort": [{ "path": "params.id" }] });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.listed, stats.opened), (ALL, ALL, 0));

    // An exact scan lists only the folder it names
    let query = json!({ "select": ["params.id"], "scan": { "year": "2022" } });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.listed), (FILES_PER_YEAR, FILES_PER_YEAR));

    // A scan that needs every folder still opens only the files it accepts
    let query = json!({ "select": ["frontmatter.n"], "scan": { "id": { "contains": "19" } } });
    let (rows, stats) = run(&dir, query);
    assert_eq!(stats.opened, rows);

    // Scans with the other tests also open only the files they accept
    for (constraint, expected) in [
        (json!({ "in": ["001", "002"] }), 2 * YEARS),
        (json!({ "gte": 190 }), 10 * YEARS),
        (json!({ "gte": "010", "lt": "020" }), 10 * YEARS),
        (json!({ "word": "007" }), YEARS),
        (json!({ "not": { "lt": 199 } }), YEARS),
        (json!({ "exists": false }), 0),
    ] {
        let query = json!({ "select": ["frontmatter.n"], "scan": { "id": constraint } });
        let (rows, stats) = run(&dir, query);
        assert_eq!((rows, stats.opened), (expected, expected), "{constraint}");
    }

    // Frontmatter does not need the body
    let (rows, stats) = run(&dir, json!({ "select": ["frontmatter.*"] }));
    assert_eq!((rows, stats.opened), (ALL, ALL));
    assert_eq!(stats.bytes_read, ALL * FIRST_READ);

    // A limit stops after the first batch, and lists only the first folder
    let query = json!({ "select": ["frontmatter.n"], "sort": latest, "limit": 1 });
    let (_, stats) = run(&dir, query);
    assert_eq!(stats.listed, FILES_PER_YEAR);
    // Files in the same folder tie, so the order comes from their paths
    assert_eq!(stats.opened, FIRST_BATCH);

    // The same without a sort, which gives path order
    let (_, stats) = run(&dir, json!({ "select": ["frontmatter.n"], "limit": 1 }));
    assert_eq!(stats.opened, FIRST_BATCH);

    // Batches grow until enough files pass the filter
    let query = json!({
        "select": ["params.id"], "filter": { "kind": "invoice" }, "sort": latest, "limit": 5,
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (5, FIRST_BATCH + 4 * FIRST_BATCH));

    // Only the final rows read their bodies
    let query = json!({
        "select": ["params.id", "body.raw"],
        "sort": [{ "path": "frontmatter.n", "direction": "desc" }],
        "limit": 3,
    });
    let (_, stats) = run(&dir, query);
    assert_eq!(stats.opened, ALL + 3);
    assert!(stats.bytes_read < ALL * FIRST_READ + 3 * (BODY + 100));

    // Bodies of every row are read along with the frontmatter
    let query = json!({ "select": ["frontmatter.n", "body.raw"], "scan": { "year": "2021" } });
    let (rows, stats) = run(&dir, query);
    assert_eq!(stats.opened, rows);

    // A limit of zero and an unknown param need no files
    for query in [
        json!({ "select": ["frontmatter.n"], "limit": 0 }),
        json!({ "select": ["frontmatter.n"], "scan": { "missing": "x" } }),
        json!({ "select": ["frontmatter.n"], "scan": { "missing": { "exists": true } } }),
    ] {
        let (rows, stats) = run(&dir, query);
        assert_eq!((rows, stats.opened), (0, 0));
    }
}
