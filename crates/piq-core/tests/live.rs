//! Queries folders that other programs change at the same time, and folders
//! with files that cannot be read.

#![cfg(unix)]

use piq_core::{BodyPart, Collection, Keys, Plan, Query};
use serde_json::{json, Map, Value};
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

type Row = Map<String, Value>;

fn run(base: &Path, pattern: &str, query: &Value) -> Result<Vec<Row>, piq_core::Error> {
    let mut collection = Collection::new(base.to_str().unwrap(), pattern);
    collection.body = vec![BodyPart::Raw];
    let query: Query = serde_json::from_value(query.clone()).unwrap();
    let rows = Plan::new(Path::new("/"), &collection, &query)?.run()?;
    Ok(serde_json::from_str(&rows.to_json(Keys::Path)).unwrap())
}

fn slugs(base: &Path, pattern: &str) -> Vec<String> {
    let rows = run(base, pattern, &json!({ "select": ["params.slug"] })).unwrap();
    rows.iter()
        .map(|row| row["params.slug"].as_str().unwrap().to_owned())
        .collect()
}

fn write(base: &Path, path: &str, text: &str) {
    let path = base.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn document(slug: &str) -> String {
    // Long enough to need two reads
    format!(
        "---\nname: {slug}\npadding: {}\n---\n{slug}",
        "x".repeat(9000)
    )
}

/// Files named `stable` never change. The others come and go, whole folders
/// included. They are moved into place, because a file that is still being
/// written looks like a damaged one.
#[test]
fn files_can_come_and_go_during_a_query() {
    const FOLDERS: usize = 4;
    const FILES: usize = 12;
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("content");
    for folder in 0..FOLDERS {
        for file in 0..FILES {
            let slug = format!("{file:02}-stable");
            write(&base, &format!("{folder}/{slug}.md"), &document(&slug));
        }
    }
    let finished = AtomicBool::new(false);
    let rounds = std::env::var("PIQ_RANDOM_CASES").map_or(300, |n| n.parse().unwrap());

    std::thread::scope(|scope| {
        for writer in 0..3 {
            let (base, finished, temp) = (&base, &finished, temp.path());
            scope.spawn(move || {
                let mut round = writer;
                while !finished.load(Ordering::Relaxed) {
                    round += 1;
                    let slug = format!("{:02}-{writer}", round % FILES);
                    let path = base.join(format!("{}/{slug}.md", round % FOLDERS));
                    let partial = temp.join(format!("{writer}.tmp"));
                    fs::write(&partial, document(&slug)).unwrap();
                    fs::rename(&partial, &path).unwrap();
                    let folder = base.join(format!("{writer}-folder"));
                    write(temp, &format!("{writer}/x.md"), &document("x"));
                    fs::rename(temp.join(writer.to_string()), &folder).unwrap();
                    fs::remove_dir_all(&folder).unwrap();
                    fs::remove_file(&path).unwrap();
                }
            });
        }

        // Stops the writers when a check fails
        struct Finish<'a>(&'a AtomicBool);
        impl Drop for Finish<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }
        let _finish = Finish(&finished);

        for round in 0..rounds {
            let limit = [None, Some(1), Some(5), Some(40)][round % 4];
            let direction = ["asc", "desc"][round / 4 % 2];
            let sort = ["params.folder", "params.slug", "frontmatter.name"][round % 3];
            // A scan that accepts every folder still tests each one as it is
            // listed, including those that are about to be deleted
            let scan = [
                json!({}),
                json!({ "folder": { "not": { "contains": "x" } } }),
            ][round / 8 % 2]
                .clone();
            let query = json!({
                "select": ["params.*", "frontmatter.name", "body.raw"],
                "scan": scan,
                "sort": [{ "path": sort, "direction": direction }],
                "limit": limit,
            });
            let rows = run(&base, "{folder}/{slug}.md", &query)
                .unwrap_or_else(|e| panic!("{} {:?} {query}", e.message, e.file));

            // Each folder has files that stay, so it has a row even when the file
            // that would be its first is deleted
            let mut unique = query.clone();
            unique["sort"] = json!([
                { "path": "params.folder" },
                { "path": "params.slug", "direction": direction },
            ]);
            unique["limitBy"] = json!({"fields":["params.folder"],"limit":1});
            unique["limit"] = json!(FOLDERS);
            unique["scan"] = json!({ "folder": { "lt": FOLDERS } });
            let unique = run(&base, "{folder}/{slug}.md", &unique).unwrap();
            let folders: Vec<_> = unique.iter().map(|row| &row["params.folder"]).collect();
            assert_eq!(folders, ["0", "1", "2", "3"]);

            for row in &rows {
                assert_eq!(row["params.slug"], row["frontmatter.name"], "{query}");
                assert_eq!(row["params.slug"], row["body.raw"], "{query}");
            }
            if let Some(limit) = limit {
                assert_eq!(rows.len(), limit, "{query}");
            }
            // The files that stay must all be there, in order
            let is_stable = |row: &&Row| row["params.slug"].as_str().unwrap().ends_with("stable");
            let mut expected = vec![];
            for folder in 0..FOLDERS {
                for file in 0..FILES {
                    expected.push((folder.to_string(), format!("{file:02}-stable")));
                }
            }
            let key = |(folder, slug): &(String, String)| match sort {
                "params.folder" => folder.clone(),
                _ => slug.clone(),
            };
            expected.sort_by(|a, b| match direction {
                "asc" => key(a).cmp(&key(b)),
                _ => key(b).cmp(&key(a)),
            });
            let actual: Vec<_> = rows
                .iter()
                .filter(is_stable)
                .map(|row| {
                    let text = |name: &str| row[name].as_str().unwrap().to_owned();
                    (text("params.folder"), text("params.slug"))
                })
                .collect();
            if limit.is_none() {
                assert_eq!(actual, expected, "{query}");
            } else {
                assert_eq!(actual, expected[..actual.len()], "{query}");
            }
        }
    });
}

#[test]
fn follows_symbolic_links() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path().join("content");
    write(temp.path(), "elsewhere/linked.md", &document("linked"));
    write(&base, "2024/real.md", &document("real"));
    symlink("../../elsewhere/linked.md", base.join("2024/file.md")).unwrap();
    symlink("../elsewhere", base.join("2025")).unwrap();
    symlink("../nowhere.md", base.join("2024/broken.md")).unwrap();
    // A loop ends where the pattern does
    symlink(".", base.join("2026")).unwrap();

    assert_eq!(slugs(&base, "{year}/{slug}.md"), ["file", "real", "linked"]);
    assert_eq!(slugs(&base, "2025/{slug}.md"), ["linked"]);
    let query = json!({
        "select": ["params.slug", "body.raw"],
        "sort": [{ "path": "params.year", "direction": "desc" }],
        "limit": 1,
    });
    let rows = run(&base, "{year}/{slug}.md", &query).unwrap();
    assert_eq!(rows[0]["body.raw"], "linked");
}

#[test]
fn names_what_it_cannot_read() {
    let temp = tempfile::tempdir().unwrap();
    let base = temp.path();
    write(base, "open/a.md", &document("a"));
    write(base, "closed/b.md", &document("b"));
    let set_mode = |path: &str, mode| {
        fs::set_permissions(base.join(path), fs::Permissions::from_mode(mode)).unwrap();
    };
    let query = json!({ "select": ["frontmatter.name"] });

    set_mode("closed/b.md", 0o000);
    // Root can read every file
    if fs::read(base.join("closed/b.md")).is_err() {
        let error = run(base, "{folder}/{slug}.md", &query).unwrap_err();
        assert!(error.file.unwrap().ends_with("closed/b.md"));
    }
    set_mode("closed", 0o000);
    if fs::read_dir(base.join("closed")).is_err() {
        let error = run(base, "{folder}/{slug}.md", &query).unwrap_err();
        assert!(error.message.contains("closed"), "{}", error.message);
    }
    set_mode("closed", 0o755);
}
