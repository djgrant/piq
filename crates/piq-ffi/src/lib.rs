//! The C interface to the engine. See `include/piq.h`.

use piq_core::{Collection, Error, Keys, Plan, Query, Value};
use serde::Deserialize;
use std::ffi::{c_char, CString};
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    /// Where a relative collection base starts
    root: PathBuf,
    collection: Collection,
    query: Query,
    #[serde(default)]
    keys: Keys,
}

fn run(request: &Request) -> Result<String, Error> {
    let Request {
        root,
        collection,
        query,
        keys,
    } = request;
    if *keys == Keys::Name {
        check_names(&query.select)?;
    }
    Ok(Plan::new(root, collection, query)?.run()?.to_json(*keys))
}

/// Rejects paths that could replace each other's value in a row. The names in a
/// wildcard depend on the document, so it can only join its own namespace.
fn check_names(select: &[String]) -> Result<(), Error> {
    fn split(path: &str) -> (&str, &str) {
        path.rsplit_once('.').unwrap_or(("", path))
    }
    for (i, path) in select.iter().enumerate() {
        let (namespace, name) = split(path);
        for other in &select[..i] {
            let (other_namespace, other_name) = split(other);
            let may_match = name == other_name || name == "*" || other_name == "*";
            if namespace != other_namespace && may_match {
                return Err(Error::new(format!(
                    "'{other}' and '{path}' can have the same name in a row. Name rows by path instead"
                )));
            }
        }
    }
    Ok(())
}

fn respond(request: &[u8]) -> String {
    let result = serde_json::from_slice::<Request>(request)
        .map_err(|e| Error::new(e.to_string()))
        .and_then(|request| run(&request));
    match result {
        Ok(rows) => format!("{{\"rows\":{rows}}}"),
        Err(error) => {
            let mut fields = vec![("message".to_owned(), Value::String(error.message))];
            fields.extend(
                error
                    .file
                    .map(|file| ("file".to_owned(), Value::String(file))),
            );
            format!("{{\"error\":{}}}", Value::Object(fields).to_json())
        }
    }
}

/// # Safety
///
/// `request` must point to `length` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn piq_query(request: *const u8, length: usize) -> *mut c_char {
    let request = std::slice::from_raw_parts(request, length);
    // A panic must not unwind into the calling language
    let response = std::panic::catch_unwind(|| respond(request))
        .unwrap_or_else(|_| r#"{"error":{"message":"The piq engine panicked"}}"#.to_owned());
    CString::new(response)
        .expect("JSON escapes control characters, so it has no NUL")
        .into_raw()
}

/// # Safety
///
/// `response` must come from [`piq_query`] and must not be used again.
#[no_mangle]
pub unsafe extern "C" fn piq_free(response: *mut c_char) {
    if !response.is_null() {
        drop(CString::from_raw(response));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    fn call(request: &str) -> String {
        unsafe {
            let response = piq_query(request.as_ptr(), request.len());
            let text = CStr::from_ptr(response).to_str().unwrap().to_owned();
            piq_free(response);
            text
        }
    }

    #[test]
    fn returns_rows_keyed_by_path() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../spec/projects").replace('\\', "/");
        let request = format!(
            r#"{{"root":"{root}","collection":{{"base":"content","path":"{{year}}/{{slug}}.md"}},
                "query":{{"scan":{{"year":"2025"}},"select":["params.slug","frontmatter.priority"]}}}}"#
        );
        assert_eq!(
            call(&request),
            r#"{"rows":[{"params.slug":"third-note","frontmatter.priority":3}]}"#
        );
    }

    #[test]
    fn names_rows_by_the_last_part_of_the_path() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../spec/projects").replace('\\', "/");
        let query = |select: &str| {
            call(&format!(
                r#"{{"root":"{root}","collection":{{"base":"content","path":"{{year}}/{{slug}}.md"}},
                    "query":{{"scan":{{"year":"2025"}},"select":{select}}},"keys":"name"}}"#
            ))
        };
        assert_eq!(
            query(r#"["params.slug","frontmatter.priority"]"#),
            r#"{"rows":[{"slug":"third-note","priority":3}]}"#
        );
        assert!(query(r#"["params.*","params.slug"]"#).starts_with(r#"{"rows":"#));
        for select in [
            r#"["params.slug","frontmatter.slug"]"#,
            r#"["params.slug","frontmatter.*"]"#,
            r#"["frontmatter.*","params.slug"]"#,
            r#"["params.*","frontmatter.*"]"#,
        ] {
            assert!(query(select).contains("can have the same name"), "{select}");
        }
    }

    #[test]
    fn returns_errors_as_data() {
        assert!(call("not json").starts_with(r#"{"error":{"message":"#));
        let missing = r#"{"root":"/nowhere","collection":{"base":".","path":"{a}"},"query":{}}"#;
        assert!(call(missing).contains("Cannot list /nowhere"));
    }
}
