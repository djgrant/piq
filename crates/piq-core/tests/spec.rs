//! Runs the shared cases in `spec/engine` against this engine.

use piq_core::{Collection, Error, Keys, Plan, Query, RecordPlan, Rows};
use serde_json::{json, Value};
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
        let actual = json!({
            "fields": plan.fields(),
            "fieldsWithoutSearch": plan.fields_without_search(),
            "limit": plan.resolver_limit(),
        });
        let mut expected = resolver.clone();
        if expected.get("fieldsWithoutSearch").is_none() {
            expected["fieldsWithoutSearch"] = expected["fields"].clone();
        }
        assert_eq!(actual, expected, "{}", case["name"]);
    }
    let Some(records) = case.get("records") else {
        // The resolver was not called, so a missing body cannot be the error
        return plan.searched(true).run("[]");
    };
    plan.searched(case["searched"] == true)
        .run(&records.to_string())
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
        for (i, case) in read_cases(&path).iter().enumerate() {
            let name = case["name"].as_str().unwrap();
            let base = root.join(path.file_stem().unwrap()).join(i.to_string());
            write_files(&base, case);
            match check(run(&base, case), &base, case) {
                Ok(()) => passed += 1,
                Err(problem) => failures.push(format!("{name}\n     {problem}")),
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
