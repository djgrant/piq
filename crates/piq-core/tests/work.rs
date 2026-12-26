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
    run_pattern(dir, "{year}/{id}.md", query)
}

fn run_pattern(dir: &TempDir, pattern: &str, query: Value) -> (usize, Stats) {
    let mut collection = Collection::new(dir.path().to_str().unwrap(), pattern);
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

    // A limit of zero needs no files
    let query = json!({ "select": ["frontmatter.n"], "limit": 0 });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (0, 0));
}

#[test]
fn scans_in_groups_rule_out_files_before_they_are_opened() {
    let dir = archive();
    for (scan, listed, expected) in [
        (
            json!({ "any": [{ "id": "001" }, { "id": { "gte": 198 } }] }),
            ALL,
            3 * YEARS,
        ),
        // Each item accepts a single folder, so the others are not listed
        (
            json!({ "any": [{ "year": 2020, "id": "001" }, { "year": 2021, "id": { "lt": 2 } }] }),
            2 * FILES_PER_YEAR,
            3,
        ),
        // Exact scans that always have to match limit what is listed
        (
            json!({ "all": [{ "year": 2022 }, { "any": [{ "id": "001" }, { "id": "002" }] }] }),
            FILES_PER_YEAR,
            2,
        ),
        (
            json!({ "all": [{ "id": "001" }, { "all": [{ "year": 2022 }, { "year": { "gt": 0 } }] }] }),
            1,
            1,
        ),
        (json!({ "any": [{ "year": 2022, "id": "001" }] }), 1, 1),
    ] {
        let query = json!({ "select": ["frontmatter.n"], "scan": scan });
        let (rows, stats) = run(&dir, query);
        let actual = (rows, stats.listed, stats.opened);
        assert_eq!(actual, (expected, listed, expected), "{scan}");
    }
}

#[test]
fn scans_rule_out_folders_before_they_are_listed() {
    let dir = archive();
    // `folders` is how many folders the scan accepts. The base is also listed
    for (scan, folders) in [
        (json!({}), YEARS),
        (json!({ "year": { "gte": 2023 } }), 2),
        (json!({ "year": { "gt": "2021", "lt": "2023" } }), 1),
        (
            json!({ "year": { "contains": "02", "ignoreCase": true } }),
            YEARS,
        ),
        (json!({ "year": { "contains": "22" } }), 1),
        (json!({ "year": { "in": [2020, "2024", "1999"] } }), 2),
        (json!({ "year": { "not": { "in": [2020, 2021] } } }), 3),
        (json!({ "year": { "exists": false } }), 0),
        (
            json!({ "any": [{ "year": 2020 }, { "year": { "lt": 2022 } }] }),
            2,
        ),
        (json!({ "any": [{ "year": 2020 }, { "id": "001" }] }), YEARS),
        (
            json!({ "all": [{ "year": { "gte": 2021 } }, { "year": { "lte": 2022 } }] }),
            2,
        ),
    ] {
        let query = json!({ "select": ["params.id"], "scan": scan });
        let (rows, stats) = run(&dir, query);
        // A scan on the year alone keeps every file in the folders it lists
        let listed = folders * FILES_PER_YEAR;
        assert_eq!(
            (stats.dirs_listed, stats.listed),
            (1 + folders, listed),
            "{scan}"
        );
        if !scan.to_string().contains("id") {
            assert_eq!(rows, listed, "{scan}");
        }
    }
}

#[test]
fn a_regex_that_matches_slash_rules_out_folders_only_where_it_must() {
    let dir = archive();
    // Without an optional folder in the pattern, the id cannot match a `/`, so
    // the scan is tested on the names of folders
    for pattern in ["{year}/{id:.+}.md", "{year}/{id:[^.]+}.md"] {
        let scan = json!({ "year": { "gte": 2023 } });
        let query = json!({ "select": ["params.id"], "scan": scan });
        let (rows, stats) = run_pattern(&dir, pattern, query);
        let listed = 2 * FILES_PER_YEAR;
        assert_eq!(
            (rows, stats.dirs_listed, stats.listed),
            (listed, 3, listed),
            "{pattern}"
        );
    }

    // With an optional folder, the names are not tested. The scan needs `b`, so
    // files that are not deep enough to have it are still not listed
    let dir = tempfile::tempdir().unwrap();
    for file in ["x/y/z.md", "x/q.md", "w/q.md"] {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    let query = json!({ "select": ["params.a"], "scan": { "b": { "exists": true } } });
    let (rows, stats) = run_pattern(&dir, "{a:.+}</{b}>/{slug}.md", query);
    assert_eq!((rows, stats.listed), (0, 1));
}

#[test]
fn scans_only_rule_out_folders_before_the_first_optional_segment() {
    let dir = tempfile::tempdir().unwrap();
    for file in ["2023/01/a.md", "2023/02/b.md", "2024/01/c.md", "2024/d.md"] {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }
    let year = json!({ "year": { "gt": 2023 } });
    let month = json!({ "month": { "gt": 1 } });
    let exact = json!({ "month": "02" });
    // The base is also counted
    for (pattern, scan, expected) in [
        ("{year}/<{month}/>{slug}.md", &year, (2, 3)),
        ("{year}/<{month}/>{slug}.md", &month, (1, 6)),
        ("{year}/<{month}/>{slug}.md", &exact, (1, 4)),
        ("{year}/<{month}/>{slug}<.md>", &exact, (1, 4)),
        ("{year}/{month}< x>/{slug}.md", &month, (1, 6)),
        ("<{lang}/>{year}/{month}/{slug}.md", &year, (1, 6)),
        ("{year}/{month}/{slug}<.md>", &month, (1, 4)),
    ] {
        let query = json!({ "select": ["file.path"], "scan": scan });
        let (rows, stats) = run_pattern(&dir, pattern, query);
        assert_eq!((rows, stats.dirs_listed), expected, "{pattern} {scan}");
    }
}

#[cfg(unix)]
#[test]
fn folders_that_cannot_be_read_only_matter_when_they_are_needed() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    for name in ["1", "2", "3x", "4x", "5x", "6"] {
        fs::create_dir(dir.path().join(name)).unwrap();
        fs::write(dir.path().join(name).join("a.md"), "").unwrap();
    }
    let set_mode = |name: &str, mode: u32| {
        fs::set_permissions(dir.path().join(name), fs::Permissions::from_mode(mode)).unwrap();
    };
    let scan = json!({ "year": { "not": { "contains": "x" } } });

    set_mode("3x", 0);
    let query = json!({ "select": ["file.path"], "scan": scan });
    let (rows, _) = run(&dir, query);
    set_mode("3x", 0o755);
    assert_eq!(rows, 3);

    // The limit is met by the first two folders. Skipping the next three must
    // not make the query go on to the last one
    set_mode("6", 0);
    let sort = json!([{ "path": "params.year" }]);
    let query = json!({ "select": ["file.path"], "scan": scan, "sort": sort, "limit": 2 });
    let (rows, _) = run(&dir, query);
    set_mode("6", 0o755);
    assert_eq!(rows, 2);
}

#[test]
fn folders_that_do_not_exist_are_not_counted() {
    let dir = tempfile::tempdir().unwrap();
    // The pattern names `posts`, so it is opened without listing the base
    let collection = Collection::new(dir.path().to_str().unwrap(), "posts/{slug}.md");
    let query: Query = serde_json::from_value(json!({ "select": ["params.slug"] })).unwrap();
    let plan = Plan::new(Path::new("/"), &collection, &query).unwrap();
    let (rows, stats) = plan.run_with_stats().unwrap();
    assert_eq!((rows.len(), stats.dirs_listed), (0, 0));
}

#[test]
fn offsets_do_no_more_work_than_they_need() {
    let dir = archive();
    let newest = json!([
        { "path": "params.year", "direction": "desc" },
        { "path": "params.id", "direction": "desc" },
    ]);

    // The path is enough to find the rows that are left out
    let query = json!({ "select": ["frontmatter.n"], "sort": newest, "offset": 50, "limit": 50 });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.listed, stats.opened), (50, FILES_PER_YEAR, 50));

    // Rows that are left out can fill whole folders
    let query = json!({ "select": ["frontmatter.n"], "sort": newest, "offset": 250, "limit": 50 });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (50, 50));

    // The same without a limit, and past the end
    let query = json!({ "select": ["frontmatter.n"], "offset": ALL - 10 });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (10, 10));
    let query = json!({ "select": ["frontmatter.n"], "offset": ALL });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (0, 0));

    // With a filter, reading stops at the same file as for a limit of 5
    let query = json!({
        "select": ["params.id"], "filter": { "kind": "invoice" }, "sort": newest,
        "offset": 3, "limit": 2,
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (2, FIRST_BATCH + 4 * FIRST_BATCH));

    // Rows that are left out do not read their bodies, whether or not their
    // files have to be opened
    let query = json!({
        "select": ["body.raw"],
        "sort": [{ "path": "frontmatter.n", "direction": "desc" }],
        "offset": 40, "limit": 3,
    });
    let (_, stats) = run(&dir, query);
    assert_eq!(stats.opened, ALL + 3);
    assert!(stats.bytes_read < ALL * FIRST_READ + 3 * (BODY + 100));
    let query = json!({ "select": ["body.raw"], "offset": 40, "limit": 3 });
    let (_, stats) = run(&dir, query);
    assert_eq!(stats.opened, 3);

    // A limit of zero still needs no files
    let query = json!({ "select": ["frontmatter.n"], "offset": 5, "limit": 0 });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (0, 0));
}

#[test]
fn unique_rows_do_no_more_work_than_they_need() {
    let dir = archive();
    let newest = json!([
        { "path": "params.year", "direction": "desc" },
        { "path": "params.id", "direction": "desc" },
    ]);
    let year = json!(["params.year"]);

    // Only the first file of each year is opened
    let query =
        json!({ "select": ["frontmatter.n"], "sort": newest, "limitBy":{"fields":year,"limit":1} });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (YEARS, YEARS));

    // Each of these files is opened once, even when the query needs its body
    let query = json!({ "select": ["frontmatter.n", "body.raw"], "sort": newest, "limitBy":{"fields":year,"limit":1} });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (YEARS, YEARS));

    let query = json!({
        "select": ["frontmatter.n", "body.raw"], "sort": newest, "limitBy":{"fields":year,"limit":1}, "limit": 3,
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (3, 3));

    // No file is opened when the path has every value
    let query =
        json!({ "select": ["params.id"], "sort": newest, "limitBy":{"fields":year,"limit":1} });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (YEARS, 0));

    // Reading stops at the limit, and rows that the offset leaves out are not opened
    let query = json!({
        "select": ["frontmatter.n"], "sort": newest, "limitBy":{"fields":year,"limit":1}, "offset": 1, "limit": 2,
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (2, 2));
    let query = json!({
        "select": ["frontmatter.n"], "sort": newest, "limitBy":{"fields":year,"limit":1}, "limit": 1,
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened, stats.listed), (1, 1, FILES_PER_YEAR));

    // With a filter, piq opens 1 file of each year, then 4 more, then 16 more, until
    // a file passes. The newest invoice is the tenth file of each year
    let query = json!({
        "select": ["params.id"], "filter": { "kind": "invoice" }, "sort": newest,
        "limitBy":{"fields":year,"limit":1},
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (YEARS, YEARS * (1 + 4 + 16)));

    // Years whose first file passes do not open another one
    let oldest = json!([{ "path": "params.id" }]);
    let query = json!({
        "select": ["params.id"], "filter": { "kind": "invoice" }, "sort": oldest,
        "limitBy":{"fields":year,"limit":1},
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (YEARS, YEARS));

    // A unique field in the frontmatter still stops at the limit
    let query = json!({
        "select": ["params.id"], "sort": newest, "limitBy":{"fields":["frontmatter.kind"],"limit":1}, "limit": 2,
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (2, FIRST_BATCH));

    // When the sort needs the files, every file that is left after the scan is
    // opened. Bodies are only read for the final rows
    let query = json!({
        "select": ["body.raw"], "scan": { "id": { "lt": 100 } }, "limitBy":{"fields":year,"limit":1},
        "sort": [{ "path": "frontmatter.n", "direction": "desc" }],
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (YEARS, ALL / 2 + YEARS));
    assert!(stats.bytes_read < ALL / 2 * FIRST_READ + YEARS * (BODY + 100));

    let query = json!({
        "select": ["frontmatter.n"], "sort": newest, "limitBy":{"fields":year,"limit":1}, "limit": 0,
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (0, 0));
}

#[test]
fn searches_do_no_more_work_than_they_need() {
    let dir = archive();
    let latest = json!([{ "path": "params.year", "direction": "desc" }]);

    // Only files that are left after the scan are opened
    let query = json!({ "select": ["params.id"], "scan": { "id": "010" }, "search": "invoice" });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (YEARS, YEARS));
    // The body is not needed once the frontmatter has every word
    assert_eq!(stats.bytes_read, YEARS * FIRST_READ);

    // Nor is it when the filter leaves the file out
    let query = json!({
        "select": ["params.id"], "filter": { "kind": "invoice" }, "search": "absent",
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (0, ALL));
    let invoices = ALL / 10;
    assert!(stats.bytes_read < ALL * FIRST_READ + invoices * (BODY + 100));

    // A limit stops at the same file as it does with a filter
    let query = json!({
        "select": ["params.id"], "search": "invoice", "sort": latest, "limit": 5,
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.listed), (5, FILES_PER_YEAR));
    assert_eq!(stats.opened, FIRST_BATCH + 4 * FIRST_BATCH);

    // The same when an offset leaves some of the rows out
    let query = json!({
        "select": ["params.id"], "search": "invoice", "sort": latest, "offset": 3, "limit": 2,
    });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (2, FIRST_BATCH + 4 * FIRST_BATCH));

    let query = json!({ "select": ["params.id"], "search": "invoice", "limit": 0 });
    let (rows, stats) = run(&dir, query);
    assert_eq!((rows, stats.opened), (0, 0));
}

#[test]
fn summaries_read_only_the_fields_they_need() {
    let dir = archive();
    for (query, expected) in [
        (json!({"aggregates":["count"]}), 1),
        (
            json!({"groupBy":["params.year"],"aggregates":["count",{"min":"params.id"}]}),
            YEARS,
        ),
        (
            json!({"groupBy":["params.year"],"aggregates":["count",{"min":"params.id"}],"limit":1}),
            1,
        ),
    ] {
        let (rows, stats) = run(&dir, query);
        assert_eq!((rows, stats.opened), (expected, 0));
    }
    let (rows, stats) = run(
        &dir,
        json!({"sort":[{"path":"params.id"}],"limitBy":{"fields":["params.year"],"limit":3},"select":["frontmatter.n"]}),
    );
    assert_eq!((rows, stats.opened), (3 * YEARS, 3 * YEARS));
    let (rows, stats) = run(
        &dir,
        json!({
            "filter":{"n":{"gte":0}},
            "sort":[{"path":"params.id"}],
            "limitBy":{"fields":["params.year"],"limit":3},
            "select":["params.id"]
        }),
    );
    assert_eq!((rows, stats.opened), (3 * YEARS, 3 * YEARS));
    let (rows, stats) = run(
        &dir,
        json!({"aggregates":[{"sum":"frontmatter.n"}],"limit":0}),
    );
    assert_eq!((rows, stats.opened, stats.listed), (0, 0, 0));
}
