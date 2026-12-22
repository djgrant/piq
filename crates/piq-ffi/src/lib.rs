//! The C interface to the engine. See `include/piq.h`.

use piq_core::{Collection, Error, Keys, Plan, Query, RecordPlan, Value};
use serde::Deserialize;
use serde_json::value::RawValue;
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
    /// Check wildcard conflicts against the fields in the result.
    #[serde(default, rename = "dynamicNames")]
    dynamic_names: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PrepareRequest {
    /// The fields that the resolver has
    fields: Vec<String>,
    /// Whether the resolver does its own search
    #[serde(default)]
    searches: bool,
    query: Query,
    #[serde(default)]
    keys: Keys,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordsRequest<'a> {
    fields: Vec<String>,
    #[serde(default)]
    searches: bool,
    query: Query,
    #[serde(default)]
    keys: Keys,
    // Which values to read depends on the query, which can come after the records
    // in the request. The records stay as text until the query has been read
    #[serde(borrow)]
    records: &'a RawValue,
}

fn parse<'a, T: Deserialize<'a>>(request: &'a [u8]) -> Result<T, Error> {
    serde_json::from_slice(request).map_err(|e| Error::new(e.to_string()))
}

fn query(request: &[u8]) -> Result<String, Error> {
    let Request {
        root,
        collection,
        query,
        keys,
        dynamic_names,
    } = parse(request)?;
    let expand = dynamic_names && keys == Keys::Name;
    if expand {
        query.check_explicit_names()?;
    } else {
        query.check_selection(keys)?;
    }
    let rows = Plan::new(&root, &collection, &query)?.run()?;
    if expand {
        rows.check_expanded_names()?;
    }
    Ok(format!("{{\"rows\":{}}}", rows.to_json(keys)))
}

fn prepare_records(request: &[u8]) -> Result<String, Error> {
    let PrepareRequest {
        fields,
        searches,
        query,
        keys,
    } = parse(request)?;
    query.check_selection(keys)?;
    let plan = RecordPlan::new(&fields, &query, searches)?;
    let prepared = serde_json::json!({
        "fields": plan.fields(),
        "limit": plan.resolver_limit(),
    });
    Ok(prepared.to_string())
}

fn query_records(request: &[u8]) -> Result<String, Error> {
    let RecordsRequest {
        fields,
        searches,
        query,
        keys,
        records,
    } = parse(request)?;
    run_records(
        PrepareRequest {
            fields,
            searches,
            query,
            keys,
        },
        records.get(),
    )
}

fn run_records(request: PrepareRequest, records: &str) -> Result<String, Error> {
    let PrepareRequest {
        fields,
        searches,
        query,
        keys,
    } = request;
    query.check_selection(keys)?;
    let rows = RecordPlan::new(&fields, &query, searches)?.run(records)?;
    Ok(format!("{{\"rows\":{}}}", rows.to_json(keys)))
}

fn respond(request: &[u8], handle: impl FnOnce(&[u8]) -> Result<String, Error>) -> String {
    handle(request).unwrap_or_else(|error| {
        let mut fields = vec![("message".to_owned(), Value::String(error.message))];
        fields.extend(
            error
                .file
                .map(|file| ("file".to_owned(), Value::String(file))),
        );
        format!("{{\"error\":{}}}", Value::Object(fields).to_json())
    })
}

/// # Safety
///
/// `request` must point to `length` readable bytes.
unsafe fn call(
    request: *const u8,
    length: usize,
    handle: impl FnOnce(&[u8]) -> Result<String, Error> + std::panic::UnwindSafe,
) -> *mut c_char {
    let request = std::slice::from_raw_parts(request, length);
    // A panic must not unwind into the calling language
    let response = std::panic::catch_unwind(|| respond(request, handle))
        .unwrap_or_else(|_| r#"{"error":{"message":"The piq engine panicked"}}"#.to_owned());
    CString::new(response)
        .expect("JSON escapes control characters, so it has no NUL")
        .into_raw()
}

// `functions` in `commands/lib/swift.ts` must list every function below

/// # Safety
///
/// `request` must point to `length` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn piq_query(request: *const u8, length: usize) -> *mut c_char {
    call(request, length, query)
}

/// # Safety
///
/// `request` must point to `length` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn piq_prepare_records(request: *const u8, length: usize) -> *mut c_char {
    call(request, length, prepare_records)
}

/// # Safety
///
/// `request` must point to `length` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn piq_query_records(request: *const u8, length: usize) -> *mut c_char {
    call(request, length, query_records)
}

/// # Safety
///
/// Both pointers must be readable for their respective lengths.
#[no_mangle]
pub unsafe extern "C" fn piq_run_records(
    request: *const u8,
    length: usize,
    records: *const u8,
    records_length: usize,
) -> *mut c_char {
    call(request, length, |request| {
        let bytes = std::slice::from_raw_parts(records, records_length);
        let text = std::str::from_utf8(bytes).map_err(|e| Error::new(e.to_string()))?;
        run_records(parse(request)?, text)
    })
}

/// # Safety
///
/// `response` must come from a function above and must not be used again.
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

    type Function = unsafe extern "C" fn(*const u8, usize) -> *mut c_char;

    fn call(request: &str) -> String {
        call_function(piq_query, request)
    }

    fn call_function(function: Function, request: &str) -> String {
        unsafe {
            let response = function(request.as_ptr(), request.len());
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
            r#"["frontmatter.*","frontmatter.a.b"]"#,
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

    #[test]
    fn queries_records() {
        let query = r#""fields":["params.id","frontmatter.n"],
            "query":{"filter":{"n":{"gt":1}},"select":["params.id"],"offset":1,"limit":2}"#;
        assert_eq!(
            call_function(piq_prepare_records, &format!("{{{query}}}")),
            r#"{"fields":["params.id","frontmatter.n"],"limit":3}"#
        );
        // Encoders can write the records before the query
        let records = [3, 1, 2].map(|n| {
            format!(r#"{{"params":{{"id":"{n}"}},"frontmatter":{{"n":{n}}},"other":[{{}}]}}"#)
        });
        let request = format!(
            r#"{{"records":[{}],"keys":"name",{query}}}"#,
            records.join(",")
        );
        assert_eq!(
            call_function(piq_query_records, &request),
            r#"{"rows":[{"id":"2"}]}"#
        );
    }

    #[test]
    fn runs_records_from_a_separate_buffer() {
        let request = br#"{"fields":["params.id"],"query":{"select":["params.id"]}}"#;
        let run = |records: &[u8]| unsafe {
            let response = piq_run_records(
                request.as_ptr(),
                request.len(),
                records.as_ptr(),
                records.len(),
            );
            let text = CStr::from_ptr(response).to_str().unwrap().to_owned();
            piq_free(response);
            text
        };
        assert_eq!(
            run(br#"[{"params":{"id":42}}]"#),
            r#"{"rows":[{"params.id":42}]}"#
        );
        assert!(run(b"[] []").contains("trailing characters"));
        assert!(run(&[0xff]).contains("utf-8"));
    }

    #[test]
    fn checks_a_query_before_there_are_records() {
        let prepare = |query: &str| {
            let fields = r#"["params.id","frontmatter.id"]"#;
            let request = format!(r#"{{"fields":{fields},"query":{query},"keys":"name"}}"#);
            call_function(piq_prepare_records, &request)
        };
        for (query, expected) in [
            (r#"{"filter":{"idd":1}}"#, "Unknown field 'frontmatter.idd'"),
            (r#"{"filter":{"id":{"word":""}}}"#, "`word` needs some text"),
            (
                r#"{"select":["params.id","frontmatter.id"]}"#,
                "can have the same name",
            ),
            (r#"{"search":" "}"#, "needs at least one word"),
            (r#"{"search":"a"}"#, "no 'body.raw' field"),
            (r#"{"search":null}"#, "expected a string"),
            (
                r#"{"limitBy":{"fields":["params.id"],"limit":1}}"#,
                "needs a sort",
            ),
            (r#"{"limitBy":"params.id"}"#, "expected struct LimitBy"),
            (r#"{"limitBy":null}"#, "expected struct LimitBy"),
            (r#"{"serch":"a"}"#, "unknown field `serch`"),
        ] {
            let response = prepare(query);
            assert!(response.contains(expected), "{query} gave {response}");
        }
        assert_eq!(prepare("{}"), r#"{"fields":[],"limit":null}"#);
    }

    #[test]
    fn searches_records_unless_the_resolver_does() {
        let query = r#""fields":["params.id","frontmatter.to","body.raw","file.path"],
            "query":{"search":"door","select":["params.id"],"limit":5}"#;
        let prepare =
            |request: &str| call_function(piq_prepare_records, &format!("{{{query}{request}}}"));
        assert_eq!(
            prepare(""),
            r#"{"fields":["params.id","frontmatter.to","body.raw"],"limit":null}"#
        );
        assert_eq!(
            prepare(r#","searches":true"#),
            r#"{"fields":["params.id"],"limit":5}"#
        );

        let run =
            |request: &str| call_function(piq_query_records, &format!("{{{query},{request}}}"));
        let records = r#""records":[{"params":{"id":1},"body":{"raw":"The door"}},
            {"params":{"id":2},"body":{"raw":""}}]"#;
        assert_eq!(run(records), r#"{"rows":[{"params.id":1}]}"#);
        assert_eq!(
            run(&format!(r#""searches":true,{records}"#)),
            r#"{"rows":[{"params.id":1},{"params.id":2}]}"#
        );
        assert!(run(r#""records":[{"params":{"id":1}}]"#).contains("without text in 'body.raw'"));
    }
}
