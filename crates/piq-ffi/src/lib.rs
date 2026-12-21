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
    } = parse(request)?;
    check_names(&query.select, keys)?;
    query.check_selection(keys == Keys::Name)?;
    let rows = Plan::new(&root, &collection, &query)?.run()?;
    Ok(format!("{{\"rows\":{}}}", rows.to_json(keys)))
}

fn prepare_records(request: &[u8]) -> Result<String, Error> {
    let PrepareRequest {
        fields,
        searches,
        query,
        keys,
    } = parse(request)?;
    check_names(&query.select, keys)?;
    query.check_selection(keys == Keys::Name)?;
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
    check_names(&query.select, keys)?;
    query.check_selection(keys == Keys::Name)?;
    let rows = RecordPlan::new(&fields, &query, searches)?.run(records.get())?;
    Ok(format!("{{\"rows\":{}}}", rows.to_json(keys)))
}

/// Rejects paths that could replace each other's value in a row that names its
/// values by [`Keys::Name`]. The names in a wildcard depend on the document, so it
/// can only join its own namespace.
fn check_names(select: &[String], keys: Keys) -> Result<(), Error> {
    if keys == Keys::Path {
        return Ok(());
    }
    fn split(path: &str) -> (&str, &str) {
        match piq_core::split_alias(path) {
            (Some(alias), _) => ("", alias),
            _ => path.rsplit_once('.').unwrap_or(("", path)),
        }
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

/// Answers a request with JSON text.
type Handler = fn(&[u8]) -> Result<String, Error>;

fn respond(request: &[u8], handle: Handler) -> String {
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
unsafe fn call(request: *const u8, length: usize, handle: Handler) -> *mut c_char {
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
