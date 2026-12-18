//! Runs the shared cases in `spec/cli` against the native command.

use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn check(project: &Path, case: &Value) -> Result<(), String> {
    let args = case["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap());
    let output = Command::new(env!("CARGO_BIN_EXE_piq"))
        .args(args)
        .current_dir(project)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();

    let exit = case["exit"].as_i64().unwrap_or(0);
    if output.status.code().map(i64::from) != Some(exit) {
        return Err(format!(
            "expected exit {exit}, got {}\n{stderr}",
            output.status
        ));
    }
    if exit == 0 && !stderr.is_empty() {
        return Err(format!("unexpected stderr: {stderr}"));
    }
    if let Some(expected) = case["stdout"].as_str() {
        if stdout != expected {
            return Err(format!("expected {expected:?}\n     got {stdout:?}"));
        }
    }
    for (name, text) in [("stdout", &stdout), ("stderr", &stderr)] {
        for expected in case[format!("{name}Contains")]
            .as_array()
            .into_iter()
            .flatten()
        {
            if !text.contains(expected.as_str().unwrap()) {
                return Err(format!(
                    "expected {name} to contain {expected}, got {text:?}"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn cli_spec() {
    let spec = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../spec");
    let cases = std::fs::read(spec.join("cli/cases.json")).unwrap();
    let cases: Vec<Value> = serde_json::from_slice(&cases).unwrap();
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let problem = check(&spec.join("projects/json"), case).err()?;
            Some(format!("{}\n     {problem}", case["name"]))
        })
        .collect();
    assert!(!cases.is_empty());
    assert!(
        failures.is_empty(),
        "{} failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
