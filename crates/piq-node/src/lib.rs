//! The Node-API addon, which Node.js, Bun and Deno can load.
//!
//! Queries and results cross as JSON text. Building JavaScript objects from
//! Rust takes a call into the runtime for each value, so `JSON.parse` is
//! faster. `sdks/typescript/src/engine.ts` gives these functions their TypeScript types.

use napi::bindgen_prelude::AsyncTask;
use napi::{Env, Error, Result, Task};
use napi_derive::napi;
use piq_core::{BodyPart, Collection, Plan, Query, Value};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    /// Where a relative collection base starts
    root: PathBuf,
    collection: Collection,
    query: Query,
}

pub struct RunQuery(String);

impl Task for RunQuery {
    type Output = String;
    type JsValue = String;

    // Runs on another thread, so the event loop stays free
    fn compute(&mut self) -> Result<String> {
        let Request {
            root,
            collection,
            query,
        } = serde_json::from_str(&self.0).map_err(to_error)?;
        let rows = Plan::new(&root, &collection, &query).and_then(|plan| plan.run());
        Ok(match rows {
            Ok(rows) => format!("{{\"rows\":{}}}", rows.to_json_documents()),
            // Returned as data, because a JavaScript error made here could not
            // carry the file
            Err(error) => {
                serde_json::json!({ "error": { "message": error.message, "file": error.file } })
                    .to_string()
            }
        })
    }

    fn resolve(&mut self, _: Env, output: String) -> Result<String> {
        Ok(output)
    }
}

fn to_error(error: impl std::fmt::Display) -> Error {
    Error::from_reason(error.to_string())
}

#[napi]
pub fn query(request: String) -> AsyncTask<RunQuery> {
    AsyncTask::new(RunQuery(request))
}

/// Returns the names of a path pattern's params.
#[napi]
pub fn path_params(pattern: String) -> Result<Vec<String>> {
    Collection::new("", pattern)
        .params()
        .map_err(|error| to_error(error.message))
}

/// Returns `null` as JSON when the text has no frontmatter.
#[napi]
pub fn parse_frontmatter(text: String) -> Result<String> {
    let fields = piq_core::parse_frontmatter(&text).map_err(|error| to_error(error.message))?;
    Ok(fields.unwrap_or(Value::Null).to_json())
}

#[napi]
pub fn parse_body(text: String, parts: String) -> Result<String> {
    let parts: Vec<BodyPart> = serde_json::from_str(&parts).map_err(to_error)?;
    Ok(piq_core::parse_body(&text, &parts).to_json())
}
