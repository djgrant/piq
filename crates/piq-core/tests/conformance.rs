//! Runs the shared cases in `conformance/` against this engine.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// Features from a case's `requires` that this engine does not have yet.
const UNSUPPORTED: &[&str] = &["headings"];

fn decode_base64(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = vec![];
    let (mut bits, mut count) = (0u32, 0);
    for byte in text.bytes().filter(|b| *b != b'=') {
        let digit = ALPHABET.iter().position(|a| *a == byte).expect("valid base64");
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

/// Returns a description of the problem when the case fails.
fn check(base: &Path, case: &Value) -> Result<(), String> {
    let plan = json!({ "base": base, "pattern": case["pattern"], "query": case["query"] });
    let result: Value = serde_json::from_str(&piq_core::query_json(&plan.to_string()))
        .map_err(|e| format!("invalid JSON output: {e}"))?;
    if let Some(expected) = case.get("error") {
        let error = result.get("error").ok_or("expected an error")?;
        if let Some(file) = expected["file"].as_str() {
            let actual = error["file"].as_str().unwrap_or_default();
            if !actual.ends_with(file) {
                return Err(format!("expected the error to name {file}, got {error}"));
            }
        }
        return Ok(());
    }
    let expected = case["rows"].to_string().replace("$BASE", base.to_str().unwrap());
    let mut expected: Vec<Value> = serde_json::from_str(&expected).unwrap();
    let mut actual = result["rows"].as_array().ok_or(format!("{result}"))?.clone();
    // Both engines write numbers in their shortest form, so 1.0 and 1 are equal
    for row in expected.iter_mut().chain(&mut actual) {
        normalise(row);
    }
    if case["query"].get("sort").is_none() {
        expected.sort_by_key(Value::to_string);
        actual.sort_by_key(Value::to_string);
    }
    if actual != expected {
        return Err(format!("expected {expected:?}\n     got {actual:?}"));
    }
    Ok(())
}

fn normalise(value: &mut Value) {
    match value {
        Value::Number(n) => *value = json!(n.as_f64()),
        Value::Array(items) => items.iter_mut().for_each(normalise),
        Value::Object(fields) => fields.values_mut().for_each(normalise),
        _ => {}
    }
}

#[test]
fn conformance() {
    let cases_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let root: PathBuf = std::env::temp_dir().join(format!("piq-conformance-{}", std::process::id()));
    let (mut passed, mut skipped, mut failures) = (0, vec![], vec![]);
    for entry in fs::read_dir(cases_dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let cases: Vec<Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        for (i, case) in cases.iter().enumerate() {
            let name = case["name"].as_str().unwrap();
            let needs = case["requires"].as_array().into_iter().flatten();
            if needs.into_iter().any(|r| UNSUPPORTED.contains(&r.as_str().unwrap())) {
                skipped.push(name.to_owned());
                continue;
            }
            let base = root.join(path.file_stem().unwrap()).join(i.to_string());
            write_files(&base, case);
            match check(&base, case) {
                Ok(()) => passed += 1,
                Err(problem) => failures.push(format!("{name}\n     {problem}")),
            }
        }
    }
    fs::remove_dir_all(&root).unwrap();
    println!("{passed} passed, skipped: {skipped:?}");
    assert!(failures.is_empty(), "{} failed:\n{}", failures.len(), failures.join("\n"));
}
