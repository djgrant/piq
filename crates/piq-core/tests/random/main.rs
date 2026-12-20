//! Runs random queries on random documents.
//!
//! `reference` is a second engine without any of the shortcuts, which says
//! what each query must return. A failure prints a small case in the format
//! of `spec/engine`. Add it there once the bug is fixed.
//!
//! `PIQ_RANDOM_CASES` sets how many cases to run.

mod damaged;
mod generate;
mod records;
mod reference;

use generate::{Collection, Scenario};
use piq_core::{Keys, Plan, Query};
use proptest::option;
use proptest::prelude::*;
use proptest::test_runner::{Config, TestCaseError};
use serde_json::{json, Map, Value};
use std::path::Path;

type Row = Map<String, Value>;

pub fn config(cases: u32) -> Config {
    let cases = std::env::var("PIQ_RANDOM_CASES").map_or(cases, |n| n.parse().unwrap());
    Config {
        cases,
        // Failures become cases in spec/engine instead
        failure_persistence: None,
        max_shrink_iters: 3000,
        ..Config::default()
    }
}

fn run(base: &Path, pattern: &str, query: &Value, threads: usize) -> Result<Vec<Row>, String> {
    let collection = json!({ "base": base, "path": pattern, "body": ["raw"] });
    let collection = serde_json::from_value(collection).unwrap();
    let query: Query = serde_json::from_value(query.clone()).map_err(|e| e.to_string())?;
    let rows = Plan::new(Path::new("/"), &collection, &query)
        .and_then(|plan| plan.threads(threads).run())
        .map_err(|e| format!("{} {:?}", e.message, e.file))?;
    let mut rows: Vec<Row> = serde_json::from_str(&rows.to_json(Keys::Path)).unwrap();
    let base = format!("{}/", base.to_str().unwrap().replace('\\', "/"));
    for value in rows.iter_mut().flat_map(|row| row.values_mut()) {
        reference::normalise(value);
        if let Some(path) = value.as_str().and_then(|s| s.strip_prefix(&base)) {
            *value = json!(path);
        }
    }
    Ok(rows)
}

fn fail(collection: &Collection, query: &Value, problem: String) -> TestCaseError {
    let files: Row = collection
        .documents
        .iter()
        .map(|d| (d.path.clone(), json!(d.text())))
        .collect();
    let case = json!({
        "files": files,
        "collection": { "path": collection.template.pattern },
        "query": query,
    });
    TestCaseError::fail(format!("{problem}\n\n{case:#}\n"))
}

proptest! {
    #![proptest_config(config(300))]

    #[test]
    fn returns_the_same_rows_as_the_reference(scenario in generate::scenario()) {
        let Scenario { collection, queries, threads } = scenario;
        let dir = collection.write();
        for query in &queries {
            let expected = reference::run(&collection, query);
            let actual = run(dir.path(), collection.template.pattern, query, threads);
            if actual.as_ref() != Ok(&expected) {
                let problem = format!("expected {expected:?}\n     got {actual:?}");
                return Err(fail(&collection, query, problem));
            }
        }
    }

    // The rules below do not use the reference, which could share a mistake
    // with the engine

    #[test]
    fn an_offset_and_a_limit_return_a_part_of_all_rows(
        scenario in generate::scenario(),
        offset in option::of(0usize..30),
        limit in option::of(0usize..30),
    ) {
        let Scenario { collection, queries, threads } = scenario;
        let dir = collection.write();
        for mut query in queries {
            let run = |query: &Value| run(dir.path(), collection.template.pattern, query, threads);
            query.as_object_mut().unwrap().remove("offset");
            query.as_object_mut().unwrap().remove("limit");
            let all = run(&query).map(|rows| {
                let rows = rows.into_iter().skip(offset.unwrap_or(0));
                rows.take(limit.unwrap_or(usize::MAX)).collect::<Vec<_>>()
            });
            query["offset"] = json!(offset);
            query["limit"] = json!(limit);
            let part = run(&query);
            if part != all {
                let problem = format!("expected from all rows {all:?}\n got {part:?}");
                return Err(fail(&collection, &query, problem));
            }
        }
    }

    #[test]
    fn scans_filters_and_searches_only_remove_rows(scenario in generate::scenario()) {
        let Scenario { collection, queries, threads } = scenario;
        let dir = collection.write();
        for mut query in queries {
            let run = |query: &Value| run(dir.path(), collection.template.pattern, query, threads);
            query.as_object_mut().unwrap().remove("offset");
            query.as_object_mut().unwrap().remove("limit");
            // When a filter leaves out the first row for a value, another row replaces it
            query.as_object_mut().unwrap().remove("uniqueBy");
            query["select"].as_array_mut().unwrap().push(json!("file.path"));
            let some = run(&query);
            for stage in ["scan", "filter", "search"] {
                let mut wider = query.clone();
                wider.as_object_mut().unwrap().remove(stage);
                let all = run(&wider);
                // Rows keep their order, so each must come after the one before
                let is_subset = match (&some, &all) {
                    (Ok(some), Ok(all)) => {
                        let mut all = all.iter();
                        some.iter().all(|row| all.any(|other| other == row))
                    }
                    _ => false,
                };
                if !is_subset {
                    let problem = format!("with {stage} {some:?}\nwithout {all:?}");
                    return Err(fail(&collection, &query, problem));
                }
            }
        }
    }
}
