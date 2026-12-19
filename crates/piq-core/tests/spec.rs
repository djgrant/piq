//! Runs the shared cases in `spec/engine` against this engine.

use piq_core::{
    parse_body, parse_frontmatter, BodyPart, Collection, Error, Keys, Plan, Query, RecordPlan, Rows,
};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn decode_base64(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = vec![];
    let (mut bits, mut count) = (0u32, 0);
    for byte in text.bytes().filter(|b| *b != b'=') {
        let digit = ALPHABET
            .iter()
            .position(|a| *a == byte)
            .expect("valid base64");
        bits = bits << 6 | digit as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}

fn write_files(base: &Path, case: &Value) {
    if case["missingBase"] == true {
        return;
    }
    fs::create_dir_all(base).unwrap();
    let write = |name: &str, contents: &[u8]| {
        let path = base.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    };
    for (name, text) in case["files"].as_object().unwrap() {
        write(name, text.as_str().unwrap().as_bytes());
    }
    for (name, text) in case["filesBase64"].as_object().into_iter().flatten() {
        write(name, &decode_base64(text.as_str().unwrap()));
    }
}

fn run(base: &Path, case: &Value) -> Result<Rows, Error> {
    let mut collection = case["collection"].clone();
    collection["base"] = json!(base);
    let invalid = |e: serde_json::Error| Error::new(e.to_string());
    let collection: Collection = serde_json::from_value(collection).map_err(invalid)?;
    let query: Query = serde_json::from_value(case["query"].clone()).map_err(invalid)?;
    Plan::new(Path::new("/"), &collection, &query)?.run()
}

/// Runs a case in `spec/engine/records`.
fn run_records(case: &Value) -> Result<Rows, Error> {
    let fields: Vec<String> = serde_json::from_value(case["fields"].clone()).unwrap();
    let query: Query =
        serde_json::from_value(case["query"].clone()).map_err(|e| Error::new(e.to_string()))?;
    let plan = RecordPlan::new(&fields, &query)?;
    if let Some(resolver) = case.get("resolver") {
        let actual = json!({ "fields": plan.fields(), "limit": plan.resolver_limit() });
        assert_eq!(actual, *resolver, "{}", case["name"]);
    }
    // Cases with an error have no records, as the query alone causes it
    plan.run(&case.get("records").unwrap_or(&json!([])).to_string())
}

/// Reads the files of a case first, and then runs its query on records with the
/// same values.
fn run_as_records(base: &Path, case: &Value) -> Result<Rows, Error> {
    let mut listing = case.clone();
    listing["query"] = json!({ "select": ["params.*", "file.path"] });
    let documents = run(base, &listing)?.to_json_documents();
    let mut records: Vec<Value> = serde_json::from_str(&documents).unwrap();
    for record in &mut records {
        let text = fs::read_to_string(record["file"]["path"].as_str().unwrap()).unwrap();
        // Some cases have malformed files, to prove that a query does not open them
        let frontmatter = parse_frontmatter(&text).ok().flatten();
        record["frontmatter"] =
            frontmatter.map_or(json!({}), |f| serde_json::from_str(&f.to_json()).unwrap());
        let body = parse_body(&text, &[BodyPart::Raw]).to_json();
        record["body"] = serde_json::from_str(&body).unwrap();
    }

    let collection = Collection::new("", case["collection"]["path"].as_str().unwrap());
    let mut fields: BTreeSet<String> = collection.select_paths()?.into_iter().collect();
    fields.remove("frontmatter.*");
    let found = records.iter().filter_map(|r| r["frontmatter"].as_object());
    let found = found.flat_map(|f| f.keys().cloned());
    let in_query = field_names(&case["query"]["filter"]);
    fields.extend(
        found
            .chain(in_query)
            .map(|name| format!("frontmatter.{name}")),
    );
    let paths = case["query"]["select"].as_array().unwrap().iter();
    let paths = paths
        .filter_map(|path| path.as_str())
        .filter(|path| !path.ends_with(".*"));
    fields.extend(paths.map(String::from));

    let mut case = case.clone();
    case["fields"] = json!(fields);
    case["records"] = json!(records);
    run_records(&case)
}

/// Returns the names in a filter, also those inside groups.
fn field_names(filter: &Value) -> Vec<String> {
    let Some(filter) = filter.as_object() else {
        return vec![];
    };
    match filter.get("any").or(filter.get("all")) {
        Some(Value::Array(items)) => items.iter().flat_map(field_names).collect(),
        _ => filter.keys().cloned().collect(),
    }
}

/// Returns a description of the problem when the case fails.
fn check(result: Result<Rows, Error>, base: &Path, case: &Value) -> Result<(), String> {
    if let Some(expected) = case.get("error") {
        let error = result.err().ok_or("expected an error")?;
        let file = expected["file"].as_str().unwrap_or_default();
        return match error.file.as_deref().unwrap_or_default().ends_with(file) {
            true => Ok(()),
            false => Err(format!("expected the error to name {file}, got {error:?}")),
        };
    }
    let rows = result.map_err(|e| e.message)?;
    let keys = if case["keys"] == "name" {
        Keys::Name
    } else {
        Keys::Path
    };
    let mut actual: Vec<Value> =
        serde_json::from_str(&rows.to_json(keys)).map_err(|e| format!("invalid JSON: {e}"))?;
    let expected = case["rows"].to_string().replace(
        "$BASE",
        &base
            .to_str()
            .unwrap()
            .replace(std::path::MAIN_SEPARATOR, "/"),
    );
    let mut expected: Vec<Value> = serde_json::from_str(&expected).unwrap();
    for row in expected.iter_mut().chain(&mut actual) {
        normalise(row);
    }
    if actual != expected {
        return Err(format!("expected {expected:?}\n     got {actual:?}"));
    }
    Ok(())
}

/// Makes `1` and `1.0` equal, as JSON does not distinguish them.
fn normalise(value: &mut Value) {
    match value {
        Value::Number(n) => *value = json!(n.as_f64()),
        Value::Array(items) => items.iter_mut().for_each(normalise),
        Value::Object(fields) => fields.values_mut().for_each(normalise),
        _ => {}
    }
}

fn read_cases(path: &Path) -> Vec<Value> {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec/engine")
}

#[test]
fn engine_spec() {
    let root: PathBuf = std::env::temp_dir().join(format!("piq-spec-{}", std::process::id()));
    let (mut passed, mut failures) = (0, vec![]);
    for entry in fs::read_dir(cases_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let file = path.file_stem().unwrap().to_str().unwrap();
        for (i, case) in read_cases(&path).iter().enumerate() {
            let name = case["name"].as_str().unwrap();
            let base = root.join(file).join(i.to_string());
            write_files(&base, case);
            let mut results = vec![("", run(&base, case))];
            // These cases are about the values, and not about reading files
            if ["filters", "groups", "offset"].contains(&file) {
                results.push((" (as records)", run_as_records(&base, case)));
            }
            for (kind, result) in results {
                match check(result, &base, case) {
                    Ok(()) => passed += 1,
                    Err(problem) => failures.push(format!("{name}{kind}\n     {problem}")),
                }
            }
        }
    }
    fs::remove_dir_all(&root).unwrap();
    report(passed, &failures);
}

#[test]
fn records_spec() {
    let (mut passed, mut failures) = (0, vec![]);
    for case in read_cases(&cases_dir().join("records/cases.json")) {
        match check(run_records(&case), Path::new(""), &case) {
            Ok(()) => passed += 1,
            Err(problem) => failures.push(format!("{}\n     {problem}", case["name"])),
        }
    }
    report(passed, &failures);
}

fn report(passed: usize, failures: &[String]) {
    println!("{passed} passed");
    assert!(passed > 0, "no cases were found");
    assert!(
        failures.is_empty(),
        "{} failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
