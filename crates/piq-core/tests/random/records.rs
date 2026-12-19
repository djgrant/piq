//! Runs random queries on records, as a custom resolver returns them.

use crate::generate::{Collection, Scenario, FIELDS};
use crate::{config, generate, reference, Row};
use piq_core::{Keys, Query, RecordPlan};
use proptest::prelude::*;
use serde_json::{json, Value};

/// Returns the documents in a random order. Some of their params have a form
/// that a path cannot give them.
fn records(collection: &Collection, seed: u64) -> Vec<Row> {
    let mut random = seed;
    let mut next = || {
        random = random.wrapping_mul(6364136223846793005).wrapping_add(1);
        random >> 32
    };
    let mut records = reference::documents(collection);
    records.sort_by_cached_key(|_| next());
    for record in &mut records {
        for (path, value) in record.iter_mut() {
            if !path.starts_with("params.") || next() % 2 == 0 {
                continue;
            }
            let text = value.as_str().unwrap();
            *value = match text.parse::<u32>() {
                Ok(number) => json!(number),
                Err(_) if text == "a" => Value::Null,
                Err(_) => json!(text.replace('ñ', "n\u{303}")),
            };
        }
    }
    records
}

/// Groups values by namespace, and leaves out those that the query does not need.
fn to_json(records: &[Row], needed: &[String]) -> String {
    let records = records.iter().map(|record| {
        let mut grouped = json!({});
        for path in needed {
            if let Some(value) = record.get(path) {
                let (namespace, name) = path.split_once('.').unwrap();
                grouped[namespace][name] = value.clone();
            }
        }
        grouped
    });
    Value::Array(records.collect()).to_string()
}

fn run(plan: &RecordPlan, records: &str) -> Result<Vec<Row>, String> {
    let rows = plan.run(records).map_err(|e| e.message)?;
    let mut rows: Vec<Row> = serde_json::from_str(&rows.to_json(Keys::Path)).unwrap();
    rows.iter_mut()
        .flat_map(|row| row.values_mut())
        .for_each(reference::normalise);
    Ok(rows)
}

proptest! {
    #![proptest_config(config(300))]

    #[test]
    fn records_return_the_same_rows_as_the_reference(
        scenario in generate::scenario(),
        seed in any::<u64>(),
    ) {
        let Scenario { collection, queries, .. } = scenario;
        let params = collection.template.params.iter().map(|name| format!("params.{name}"));
        let fields: Vec<String> = params
            .chain(FIELDS.iter().map(|name| format!("frontmatter.{name}")))
            .chain(["frontmatter.padding", "file.path", "body.raw", "params.missing"].map(String::from))
            .collect();
        let all = records(&collection, seed);
        for query in &queries {
            let matching = reference::matching(all.clone(), query);
            let expected = reference::select(matching.clone(), query);
            for searches in [false, true] {
                let parsed: Query = serde_json::from_value(query.clone()).unwrap();
                let plan = RecordPlan::new(&fields, &parsed, searches).unwrap();
                // A resolver can apply the filters, the search and the sort itself,
                // and then stop at the limit
                let limit = plan.resolver_limit().unwrap_or(usize::MAX);
                let enough = &matching[..matching.len().min(limit)];
                let mut answers = vec![enough];
                if !searches {
                    // It can also ignore the query and return every record. With
                    // `searches`, piq would not notice records without the search
                    answers.push(&all);
                }
                for records in answers {
                    let records = to_json(records, plan.fields());
                    let actual = run(&plan, &records);
                    if actual.as_ref() != Ok(&expected) {
                        let records: Value = serde_json::from_str(&records).unwrap();
                        let case = json!({
                            "fields": fields, "records": records, "query": query, "searches": searches,
                        });
                        let problem = format!("expected {expected:?}\n     got {actual:?}");
                        return Err(TestCaseError::fail(format!("{problem}\n\n{case:#}\n")));
                    }
                }
            }
        }
    }
}
