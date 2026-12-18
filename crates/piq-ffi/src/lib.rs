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
}

fn respond(request: &[u8]) -> String {
    let result = serde_json::from_slice::<Request>(request)
        .map_err(|e| Error::new(e.to_string()))
        .and_then(|r| Plan::new(&r.root, &r.collection, &r.query)?.run());
    match result {
        Ok(rows) => format!("{{\"rows\":{}}}", rows.to_json(Keys::Path)),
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
    fn returns_errors_as_data() {
        assert!(call("not json").starts_with(r#"{"error":{"message":"#));
        let missing = r#"{"root":"/nowhere","collection":{"base":".","path":"{a}"},"query":{}}"#;
        assert!(call(missing).contains("Cannot list /nowhere"));
    }
}
