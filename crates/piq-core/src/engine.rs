//! Query execution: list, match, read, filter, sort, limit, load bodies.

use crate::constraint::Constraint;
use crate::frontmatter::{find_fence, parse_keys, Fence};
use crate::parallel::parallel_map;
use crate::pattern::{Captures, Pattern};
use crate::value::{compare, compare_str, write_json_string, Value};
use crate::walk::walk;
use serde_json::Value as Json;
use std::cmp::Ordering;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::Instant;

#[derive(Debug)]
pub struct Error {
    pub message: String,
    /// The document at fault, when there is one
    pub file: Option<String>,
}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Self { message, file: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Field {
    Param(usize),
    /// Index into [`Query::keys`]
    Frontmatter(usize),
    FilePath,
    BodyRaw,
    /// A name the collection does not have, which is missing from every row
    Unknown,
}

pub struct Query {
    base: String,
    pattern: Pattern,
    scan: Vec<(usize, Constraint)>,
    /// Set when a scan names a param the pattern does not have
    scan_never: bool,
    /// Constraint for each entry of `keys`
    filter: Vec<Option<Constraint>>,
    has_filter: bool,
    keys: Vec<String>,
    select: Vec<(String, Field)>,
    sort: Vec<(Field, bool)>,
    limit: Option<usize>,
    pub threads: usize,
}

/// Work done and time taken by a query, in microseconds.
#[derive(Debug, Default, Clone)]
pub struct Stats {
    pub listed: usize,
    pub opened: usize,
    pub list_us: f64,
    pub match_us: f64,
    pub read_us: f64,
    pub finish_us: f64,
}

pub struct Output {
    /// Rows as a JSON array of objects keyed by select path
    pub json: String,
    pub rows: usize,
    pub stats: Stats,
}

struct Candidate {
    path: String,
    captures: Captures,
}

struct Row {
    candidate: usize,
    values: Vec<Option<Value>>,
    body: Option<String>,
}

const FIRST_READ: usize = 8192;

impl Query {
    /// Builds a query from a plan:
    /// `{ base, pattern, query: { scan, filter, select, sort, limit } }`.
    pub fn parse(plan: &Json) -> Result<Self, Error> {
        let text = |name: &str| {
            plan[name]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("The plan needs a string '{name}'"))
        };
        let pattern = Pattern::parse(&text("pattern")?)?;
        let query = &plan["query"];
        let mut keys: Vec<String> = vec![];

        let mut filter = vec![];
        for (key, constraint) in query["filter"].as_object().into_iter().flatten() {
            keys.push(key.clone());
            filter.push(Some(Constraint::parse(constraint)?));
        }
        let has_filter = !filter.is_empty();

        let mut scan = vec![];
        let mut scan_never = false;
        for (name, constraint) in query["scan"].as_object().into_iter().flatten() {
            if constraint.is_null() {
                continue;
            }
            let constraint = Constraint::parse_scan(constraint)?;
            match pattern.params.iter().position(|p| p == name) {
                Some(index) => scan.push((index, constraint)),
                None => scan_never = true,
            }
        }

        let mut field = |path: &str| -> Result<Field, String> {
            let (namespace, name) = path.split_once('.').unwrap_or((path, ""));
            Ok(match (namespace, name) {
                (_, "*") => return Err(format!("Wildcards are not supported yet: {path}")),
                ("params", name) => pattern
                    .params
                    .iter()
                    .position(|p| p == name)
                    .map_or(Field::Unknown, Field::Param),
                ("frontmatter", name) => {
                    let index = keys.iter().position(|k| k == name).unwrap_or_else(|| {
                        keys.push(name.to_owned());
                        keys.len() - 1
                    });
                    Field::Frontmatter(index)
                }
                ("file", "path") => Field::FilePath,
                ("body", "raw") => Field::BodyRaw,
                ("body", _) => return Err(format!("Not supported yet: {path}")),
                _ => Field::Unknown,
            })
        };
        let mut select = vec![];
        for path in query["select"].as_array().into_iter().flatten() {
            let path = path.as_str().ok_or_else(|| "select paths must be strings".to_owned())?;
            select.push((path.to_owned(), field(path)?));
        }
        let mut sort = vec![];
        for key in query["sort"].as_array().into_iter().flatten() {
            let path = key["path"].as_str().ok_or_else(|| "sort needs a path".to_owned())?;
            let field = field(path)?;
            if field == Field::BodyRaw {
                return Err(format!("Sorting by {path} is not supported yet").into());
            }
            sort.push((field, key["direction"] == "desc"));
        }
        let limit = match &query["limit"] {
            Json::Null => None,
            n => Some(n.as_u64().ok_or_else(|| "limit must be a non-negative integer".to_owned())?
                as usize),
        };
        filter.resize(keys.len(), None);

        Ok(Self {
            base: text("base")?,
            pattern,
            scan,
            scan_never,
            filter,
            has_filter,
            keys,
            select,
            sort,
            limit,
            threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
        })
    }

    pub fn run(&self) -> Result<Output, Error> {
        let mut stats = Stats::default();
        let mut clock = Instant::now();
        let mut lap = || {
            let us = clock.elapsed().as_secs_f64() * 1e6;
            clock = Instant::now();
            us
        };

        let paths = self.list()?;
        stats.listed = paths.len();
        stats.list_us = lap();

        let mut candidates: Vec<Candidate> = paths
            .into_iter()
            .filter_map(|path| {
                let captures = self.pattern.captures(&path)?;
                let candidate = Candidate { path, captures };
                let matches = self.scan.iter().all(|(index, constraint)| {
                    candidate.param(*index).is_some_and(|p| constraint.matches_str(p))
                });
                matches.then_some(candidate)
            })
            .collect();
        stats.match_us = lap();

        let mut rows = self.read_rows(&mut candidates, &mut stats)?;
        stats.read_us = lap();

        if !self.sort.is_empty() {
            rows.sort_unstable_by(|a, b| self.compare_rows(a, b, &candidates));
        }
        if let Some(limit) = self.limit {
            rows.truncate(limit);
        }
        if self.defers_bodies() {
            let bodies = parallel_map(&rows, self.threads, 8, Vec::new, |buffer, row| {
                self.read_body(&candidates[row.candidate], buffer)
            });
            stats.opened += rows.len();
            for (row, body) in rows.iter_mut().zip(bodies) {
                row.body = Some(body?);
            }
        }
        let json = self.render(&rows, &candidates);
        stats.finish_us = lap();
        Ok(Output { json, rows: rows.len(), stats })
    }

    fn list(&self) -> Result<Vec<String>, Error> {
        if self.scan_never {
            return Ok(vec![]);
        }
        let mut exact = vec![None; self.pattern.params.len()];
        let mut required = vec![false; self.pattern.params.len()];
        for (index, constraint) in &self.scan {
            required[*index] = true;
            if let Constraint::Equals(Value::String(s)) = constraint {
                exact[*index] = Some(s.clone());
            }
        }
        let variants = self.pattern.variants(&exact, &required);
        walk(Path::new(&self.base), &variants, self.threads)
            .map_err(|e| format!("Cannot list {}: {e}", self.base).into())
    }

    fn selects_body(&self) -> bool {
        self.select.iter().any(|(_, f)| *f == Field::BodyRaw)
    }

    /// With a limit, most rows that are read may be dropped, so bodies wait
    /// until the final rows are known. Otherwise reading each file once is
    /// cheaper.
    fn defers_bodies(&self) -> bool {
        self.selects_body() && self.limit.is_some()
    }

    /// Counts the leading sort keys that are known without opening files.
    fn path_sort_keys(&self) -> usize {
        self.sort
            .iter()
            .take_while(|(f, _)| !matches!(f, Field::Frontmatter(_)))
            .count()
    }

    /// Reads candidates and returns those that pass the filter.
    ///
    /// When the leading sort keys come from the path, candidates are read in
    /// that order, and reading stops once no later file can be in the result.
    /// This reorders `candidates`.
    fn read_rows(
        &self,
        candidates: &mut [Candidate],
        stats: &mut Stats,
    ) -> Result<Vec<Row>, Error> {
        let path_keys = self.path_sort_keys();
        let ordered = path_keys > 0 || self.sort.is_empty();
        let opens = !self.keys.is_empty() || (self.selects_body() && !self.defers_bodies());
        let mut size = match self.limit {
            Some(0) => return Ok(vec![]),
            Some(limit) if ordered => limit.max(16),
            _ => candidates.len(),
        };

        let mut rows: Vec<Row> = vec![];
        let mut start = 0;
        while start < candidates.len() {
            let end = (start + size).min(candidates.len());
            if self.limit.is_some() && path_keys > 0 {
                let order =
                    |a: &Candidate, b: &Candidate| self.compare_paths(a, b, path_keys);
                let rest = &mut candidates[start..];
                if end - start < rest.len() {
                    rest.select_nth_unstable_by(end - start, order);
                }
                rest[..end - start].sort_unstable_by(order);
            }
            let chunk = &candidates[start..end];
            if opens {
                stats.opened += chunk.len();
                let read = parallel_map(
                    chunk,
                    self.threads,
                    16,
                    || (Vec::new(), Vec::new()),
                    |(buffer, values), candidate| self.read(candidate, buffer, values),
                );
                for (i, result) in read.into_iter().enumerate() {
                    if let Some((values, body)) = result? {
                        rows.push(Row { candidate: start + i, values, body });
                    }
                }
            } else {
                rows.extend(
                    (start..end).map(|candidate| Row { candidate, values: vec![], body: None }),
                );
            }
            if let Some(limit) = self.limit.filter(|&l| ordered && rows.len() >= l) {
                // Later sort keys can still reorder files that tie on the path
                // keys, so the whole tied group must be read
                let last_kept = &candidates[rows[limit - 1].candidate];
                let group_done = path_keys == self.sort.len()
                    || self.compare_path_keys(last_kept, &candidates[end - 1], path_keys)
                        != Ordering::Equal;
                if group_done {
                    break;
                }
            }
            start = end;
            size *= 4;
        }
        Ok(rows)
    }

    fn error(&self, candidate: &Candidate, message: impl std::fmt::Display) -> Error {
        let file = self.display_path(candidate);
        Error { message: format!("{message} in {file}"), file: Some(file) }
    }

    fn open(&self, candidate: &Candidate) -> Result<File, Error> {
        File::open(Path::new(&self.base).join(&candidate.path))
            .map_err(|e| self.error(candidate, e))
    }

    /// Reads one document. Returns `None` when the filter rejects it.
    #[allow(clippy::type_complexity)]
    fn read(
        &self,
        candidate: &Candidate,
        buffer: &mut Vec<u8>,
        values: &mut Vec<Option<Value>>,
    ) -> Result<Option<(Vec<Option<Value>>, Option<String>)>, Error> {
        let mut file = self.open(candidate)?;
        let mut len = 0;
        if !self.keys.is_empty() {
            let mut searched = 0;
            let (start, end) = loop {
                if buffer.len() < len + FIRST_READ {
                    buffer.resize(len + FIRST_READ.max(len), 0);
                }
                let read = file
                    .read(&mut buffer[len..])
                    .map_err(|e| self.error(candidate, e))?;
                len += read;
                match find_fence(&buffer[..len], searched) {
                    Fence::Closed { start, end, .. } => break (start, end),
                    Fence::Open if read > 0 => searched = len,
                    Fence::Open if len == 0 => {
                        return Err(self.error(candidate, "missing YAML frontmatter block"))
                    }
                    Fence::Open => {
                        return Err(
                            self.error(candidate, "opening frontmatter fence is not closed")
                        )
                    }
                    Fence::Missing => {
                        return Err(self.error(candidate, "missing YAML frontmatter block"))
                    }
                    Fence::Malformed => {
                        return Err(self.error(
                            candidate,
                            "opening frontmatter fence must be followed by a newline",
                        ))
                    }
                }
            };
            let yaml = String::from_utf8_lossy(&buffer[start..end]);
            let accept = |i: usize, value: &Value| match &self.filter[i] {
                Some(constraint) => constraint.matches(Some(value)),
                None => true,
            };
            if !parse_keys(&yaml, &self.keys, values, accept) {
                return Ok(None);
            }
            let lacks_filtered = self.has_filter
                && self.filter.iter().zip(values.iter()).any(|(f, v)| f.is_some() && v.is_none());
            if lacks_filtered {
                return Ok(None);
            }
        }
        let body = if self.selects_body() && !self.defers_bodies() {
            buffer.truncate(len);
            file.read_to_end(buffer).map_err(|e| self.error(candidate, e))?;
            Some(extract_body(buffer))
        } else {
            None
        };
        Ok(Some((std::mem::take(values), body)))
    }

    fn read_body(&self, candidate: &Candidate, buffer: &mut Vec<u8>) -> Result<String, Error> {
        buffer.clear();
        self.open(candidate)?
            .read_to_end(buffer)
            .map_err(|e| self.error(candidate, e))?;
        Ok(extract_body(buffer))
    }

    fn display_path(&self, candidate: &Candidate) -> String {
        format!("{}/{}", self.base.trim_end_matches('/'), candidate.path)
    }

    fn compare_path_keys(&self, a: &Candidate, b: &Candidate, keys: usize) -> Ordering {
        self.sort[..keys]
            .iter()
            .map(|(field, descending)| compare_path_field(*field, *descending, a, b))
            .find(|o| o.is_ne())
            .unwrap_or(Ordering::Equal)
    }

    fn compare_paths(&self, a: &Candidate, b: &Candidate, keys: usize) -> Ordering {
        self.compare_path_keys(a, b, keys)
            .then_with(|| compare_str(&a.path, &b.path))
    }

    fn compare_rows(&self, a: &Row, b: &Row, candidates: &[Candidate]) -> Ordering {
        let (ca, cb) = (&candidates[a.candidate], &candidates[b.candidate]);
        self.sort
            .iter()
            .map(|(field, descending)| match field {
                Field::Frontmatter(i) => {
                    compare(a.values[*i].as_ref(), b.values[*i].as_ref(), *descending)
                }
                field => compare_path_field(*field, *descending, ca, cb),
            })
            .find(|o| o.is_ne())
            .unwrap_or_else(|| compare_str(&ca.path, &cb.path))
    }

    fn render(&self, rows: &[Row], candidates: &[Candidate]) -> String {
        let names: Vec<String> = self
            .select
            .iter()
            .map(|(path, _)| {
                let mut name = String::new();
                write_json_string(path, &mut name);
                name
            })
            .collect();
        let mut out = String::from("[");
        for (i, row) in rows.iter().enumerate() {
            out.push_str(if i > 0 { ",{" } else { "{" });
            let candidate = &candidates[row.candidate];
            let mut first = true;
            for ((_, field), name) in self.select.iter().zip(&names) {
                let mut key = |out: &mut String| {
                    if !std::mem::take(&mut first) {
                        out.push(',');
                    }
                    out.push_str(name);
                    out.push(':');
                };
                match field {
                    Field::Param(index) => {
                        if let Some(value) = candidate.param(*index) {
                            key(&mut out);
                            write_json_string(value, &mut out);
                        }
                    }
                    Field::Frontmatter(index) => {
                        if let Some(value) = &row.values[*index] {
                            key(&mut out);
                            value.write_json(&mut out);
                        }
                    }
                    Field::FilePath => {
                        key(&mut out);
                        write_json_string(&self.display_path(candidate), &mut out);
                    }
                    Field::BodyRaw => {
                        if let Some(body) = &row.body {
                            key(&mut out);
                            write_json_string(body, &mut out);
                        }
                    }
                    Field::Unknown => {}
                }
            }
            out.push('}');
        }
        out.push(']');
        out
    }
}

impl Candidate {
    fn param(&self, index: usize) -> Option<&str> {
        self.captures[index].map(|(start, end)| &self.path[start as usize..end as usize])
    }
}

fn compare_path_field(field: Field, descending: bool, a: &Candidate, b: &Candidate) -> Ordering {
    let order = match field {
        Field::Param(index) => match (a.param(index), b.param(index)) {
            (Some(a), Some(b)) => compare_str(a, b),
            // Missing values come last in both directions
            (None, Some(_)) => return Ordering::Greater,
            (Some(_), None) => return Ordering::Less,
            (None, None) => Ordering::Equal,
        },
        Field::FilePath => compare_str(&a.path, &b.path),
        _ => Ordering::Equal,
    };
    if descending {
        order.reverse()
    } else {
        order
    }
}

fn extract_body(bytes: &[u8]) -> String {
    let start = match find_fence(bytes, 0) {
        Fence::Closed { body, .. } => body,
        _ if bytes.starts_with(b"\xef\xbb\xbf") => 3,
        _ => 0,
    };
    String::from_utf8_lossy(&bytes[start..])
        .trim_start_matches(['\r', '\n'])
        .to_owned()
}
