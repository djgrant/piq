//! The piq query engine.
//!
//! Queries arrive as plain data, so any language can build them. The C
//! interface below takes a JSON plan and returns JSON rows.

mod constraint;
mod engine;
mod frontmatter;
mod parallel;
mod pattern;
mod value;
mod walk;

pub use engine::{Error, Output, Query, Stats};

use value::write_json_string;

/// Runs a JSON plan and returns `{"rows":[...]}` or
/// `{"error":{"message":...,"file":...}}`.
pub fn query_json(plan: &str) -> String {
    let result = serde_json::from_str(plan)
        .map_err(|e| Error::from(format!("The plan is not valid JSON: {e}")))
        .and_then(|plan| Query::parse(&plan)?.run());
    match result {
        Ok(output) => format!("{{\"rows\":{}}}", output.json),
        Err(error) => {
            let mut out = String::from("{\"error\":{\"message\":");
            write_json_string(&error.message, &mut out);
            if let Some(file) = &error.file {
                out.push_str(",\"file\":");
                write_json_string(file, &mut out);
            }
            out.push_str("}}");
            out
        }
    }
}

/// Runs the UTF-8 JSON plan at `plan` and returns a NUL-terminated result,
/// which the caller must release with [`piq_free`].
///
/// # Safety
///
/// `plan` must point to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn piq_query(plan: *const u8, len: usize) -> *mut std::ffi::c_char {
    let plan = String::from_utf8_lossy(std::slice::from_raw_parts(plan, len));
    // A panic must not unwind into the calling language
    let json = std::panic::catch_unwind(|| query_json(&plan))
        .unwrap_or_else(|_| r#"{"error":{"message":"The piq engine panicked"}}"#.to_owned());
    std::ffi::CString::new(json)
        .expect("control characters are escaped, so JSON has no NUL")
        .into_raw()
}

/// Releases a result from [`piq_query`].
///
/// # Safety
///
/// `result` must come from [`piq_query`] and must not be used again.
#[no_mangle]
pub unsafe extern "C" fn piq_free(result: *mut std::ffi::c_char) {
    drop(std::ffi::CString::from_raw(result));
}
