//! The piq query engine.
//!
//! A [`Collection`] says where documents are, and a [`Query`] says which
//! values to return from them. Both are plain data with a JSON form, so any
//! language can build them. [`Plan`] combines the two and runs them:
//!
//! ```no_run
//! # fn main() -> Result<(), piq_core::Error> {
//! use piq_core::{Collection, Plan, Query};
//!
//! let collection = Collection::new("posts", "{year}/{slug}.md");
//! let query = Query::select(["params.slug", "frontmatter.title"]).limit(10);
//! let rows = Plan::new("/work/blog".as_ref(), &collection, &query)?.run()?;
//! # Ok(())
//! # }
//! ```
//!
//! A [`RecordPlan`] runs the same queries on records from somewhere else, such
//! as a database.
//!
//! `spec/engine` defines the behaviour every engine must share.

mod collection;
mod conditions;
mod constraint;
mod document;
mod engine;
mod error;
mod field;
mod group;
#[cfg(test)]
mod models;
mod path_pattern;
mod plan;
mod query;
mod records;
mod rows;
mod search;
mod summary;
mod unicode;
mod value;

pub use collection::{BodyPart, Collection};
pub use conditions::Conditions;
pub use constraint::{Bound, Constraint, Range};
pub use document::{parse_body, parse_frontmatter};
pub use engine::Stats;
pub use error::Error;
pub use field::{Field, FieldType};
pub use plan::Plan;
pub use query::{split_alias, Direction, LimitBy, Query, SortKey};
pub use records::RecordPlan;
pub use rows::{Entry, Keys, Rows};
pub use summary::{Aggregate, Summary};
pub use value::{js_number, Value};
