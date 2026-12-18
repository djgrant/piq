//! Query execution.
//!
//! Files are listed, matched against the path pattern, read and filtered,
//! then sorted and limited. Two rules keep the number of opened files low:
//!
//! - Files are not opened when the path has everything the query needs.
//! - With a limit, and when the leading sort keys come from the path, files
//!   are read in sort order and reading stops once the result is complete.

mod candidate;
mod list;
mod parallel;
mod read;

use crate::plan::{Field, Plan};
use crate::value::{compare, compare_str};
use crate::{BodyPart, Direction, Error, Rows, Value};
use candidate::Candidate;
use parallel::parallel_map;
use read::Contents;
use std::cmp::Ordering;
use std::time::{Duration, Instant};

/// Work done and time taken by a query.
#[derive(Debug, Default, Clone)]
pub struct Stats {
    /// Files found in directories that the pattern can match
    pub listed: usize,
    /// Times a file was opened
    pub opened: usize,
    pub list_time: Duration,
    pub match_time: Duration,
    pub read_time: Duration,
    /// Time spent sorting, loading deferred bodies and building rows
    pub finish_time: Duration,
}

/// A document that passed the filter.
struct Document {
    /// Index into the candidates
    candidate: usize,
    contents: Contents,
}

/// The fewest files to read before checking whether the limit is met.
const FIRST_BATCH: usize = 16;

impl Plan {
    pub fn run(&self) -> Result<Rows, Error> {
        self.run_with_stats().map(|(rows, _)| rows)
    }

    pub fn run_with_stats(&self) -> Result<(Rows, Stats), Error> {
        let mut stats = Stats::default();
        let mut clock = Instant::now();
        let mut lap = || std::mem::replace(&mut clock, Instant::now()).elapsed();

        let paths = self.list()?;
        stats.listed = paths.len();
        stats.list_time = lap();

        let mut candidates: Vec<Candidate> =
            paths.into_iter().filter_map(|path| self.match_path(path)).collect();
        stats.match_time = lap();

        let mut documents = self.read_documents(&mut candidates, &mut stats)?;
        stats.read_time = lap();

        if !self.sort.is_empty() {
            documents.sort_unstable_by(|a, b| self.compare_documents(a, b, &candidates));
        }
        documents.truncate(self.limit.unwrap_or(usize::MAX));
        if self.defers_bodies() {
            let bodies = parallel_map(&documents, self.threads, 8, Vec::new, |buffer, document| {
                self.read_body(&candidates[document.candidate], buffer)
            });
            stats.opened += documents.len();
            for (document, body) in documents.iter_mut().zip(bodies) {
                document.contents.body = body?;
            }
        }
        let rows = documents
            .iter()
            .map(|document| {
                let candidate = &candidates[document.candidate];
                self.select
                    .iter()
                    .map(|field| self.value(*field, candidate, &document.contents))
                    .collect()
            })
            .collect();
        stats.finish_time = lap();
        Ok((Rows { columns: self.columns.clone(), rows }, stats))
    }

    fn list(&self) -> Result<Vec<String>, Error> {
        if self.matches_nothing {
            return Ok(vec![]);
        }
        let mut exact = vec![None; self.pattern.params.len()];
        let mut required = vec![false; self.pattern.params.len()];
        for (index, constraint) in &self.scan {
            required[*index] = true;
            exact[*index] = constraint.exact_str().map(str::to_owned);
        }
        let variants = self.pattern.variants(&exact, &required);
        list::list_files(&self.dir, &variants, self.threads)
            .map_err(|e| Error::new(format!("Cannot list {}: {e}", self.dir.display())))
    }

    fn match_path(&self, path: String) -> Option<Candidate> {
        let captures = self.pattern.captures(&path)?;
        let candidate = Candidate { path, captures };
        self.scan
            .iter()
            .all(|(i, constraint)| candidate.param(*i).is_some_and(|p| constraint.matches_str(p)))
            .then_some(candidate)
    }

    /// Reads candidates and returns those that pass the filter. This reorders
    /// `candidates`.
    fn read_documents(
        &self,
        candidates: &mut [Candidate],
        stats: &mut Stats,
    ) -> Result<Vec<Document>, Error> {
        let path_keys = self.leading_path_keys();
        let can_stop_early = path_keys > 0 || self.sort.is_empty();
        let mut size = match self.limit {
            Some(0) => return Ok(vec![]),
            Some(limit) if can_stop_early => limit.max(FIRST_BATCH),
            _ => candidates.len(),
        };

        let mut documents: Vec<Document> = vec![];
        let mut start = 0;
        while start < candidates.len() {
            let end = (start + size).min(candidates.len());
            if self.limit.is_some() && path_keys > 0 {
                // Only the next batch has to be in order, so the rest is not
                // sorted
                let order = |a: &Candidate, b: &Candidate| {
                    self.compare_path_keys(a, b, path_keys)
                        .then_with(|| compare_str(&a.path, &b.path))
                };
                let rest = &mut candidates[start..];
                if end - start < rest.len() {
                    rest.select_nth_unstable_by(end - start, order);
                }
                rest[..end - start].sort_unstable_by(order);
            }

            let batch = &candidates[start..end];
            if self.reads_files() {
                stats.opened += batch.len();
                let read = parallel_map(batch, self.threads, 16, Vec::new, |buffer, candidate| {
                    self.read(candidate, buffer)
                });
                for (i, contents) in read.into_iter().enumerate() {
                    if let Some(contents) = contents? {
                        documents.push(Document { candidate: start + i, contents });
                    }
                }
            } else {
                documents.extend((start..end).map(|candidate| Document {
                    candidate,
                    contents: Contents::default(),
                }));
            }

            if let Some(limit) = self.limit.filter(|l| can_stop_early && documents.len() >= *l) {
                // Later sort keys can still reorder files that tie on the path
                // keys, so the whole tied group must be read
                let last_kept = &candidates[documents[limit - 1].candidate];
                let group_done = path_keys == self.sort.len()
                    || self.compare_path_keys(last_kept, &candidates[end - 1], path_keys).is_ne();
                if group_done {
                    break;
                }
            }
            start = end;
            size *= 4;
        }
        Ok(documents)
    }

    fn selects_body(&self) -> bool {
        let sort = self.sort.iter().map(|(field, _)| field);
        self.select.iter().chain(sort).any(|f| matches!(f, Field::Body(_) | Field::AllBody))
    }

    /// With a limit, most documents that are read may be dropped, so bodies
    /// wait until the final rows are known. Otherwise reading each file once
    /// is cheaper.
    fn defers_bodies(&self) -> bool {
        let sorts_by_body = self.sort.iter().any(|(f, _)| matches!(f, Field::Body(_)));
        self.limit.is_some() && self.selects_body() && !sorts_by_body
    }

    fn reads_frontmatter(&self) -> bool {
        !self.keys.is_empty() || self.select.contains(&Field::AllFrontmatter)
    }

    fn reads_files(&self) -> bool {
        self.reads_frontmatter() || (self.selects_body() && !self.defers_bodies())
    }

    /// Counts the leading sort keys that are known without opening files.
    fn leading_path_keys(&self) -> usize {
        self.sort
            .iter()
            .take_while(|(f, _)| matches!(f, Field::Param(_) | Field::FilePath | Field::Unknown))
            .count()
    }

    fn compare_path_keys(&self, a: &Candidate, b: &Candidate, keys: usize) -> Ordering {
        self.sort[..keys]
            .iter()
            .map(|(field, direction)| a.compare(b, *field, *direction))
            .find(|order| order.is_ne())
            .unwrap_or(Ordering::Equal)
    }

    fn compare_documents(&self, a: &Document, b: &Document, candidates: &[Candidate]) -> Ordering {
        let (ca, cb) = (&candidates[a.candidate], &candidates[b.candidate]);
        self.sort
            .iter()
            .map(|(field, direction)| match field {
                Field::Frontmatter(i) => {
                    let [a, b] = [a, b].map(|d| d.contents.values[*i].as_ref());
                    compare(a, b, *direction)
                }
                Field::Body(_) => {
                    let [a, b] = [(a, ca), (b, cb)].map(|(d, c)| self.value(*field, c, &d.contents));
                    compare(a.as_ref(), b.as_ref(), *direction)
                }
                field => ca.compare(cb, *field, *direction),
            })
            .find(|order| order.is_ne())
            .unwrap_or_else(|| compare_str(&ca.path, &cb.path))
    }

    fn file_path(&self, candidate: &Candidate) -> String {
        let base = self.base.trim_end_matches('/');
        match base.strip_prefix("./").unwrap_or(base) {
            "" | "." => candidate.path.clone(),
            base => format!("{base}/{}", candidate.path),
        }
    }

    fn value(&self, field: Field, candidate: &Candidate, contents: &Contents) -> Option<Value> {
        let param = |i| candidate.param(i).map(|p| Value::String(p.to_owned()));
        let body = |part| read::body_value(part, contents);
        match field {
            Field::Param(index) => param(index),
            Field::AllParams => Some(Value::Object(
                self.pattern
                    .params
                    .iter()
                    .enumerate()
                    .filter_map(|(i, name)| Some((name.clone(), param(i)?)))
                    .collect(),
            )),
            Field::Frontmatter(index) => contents.values[index].clone(),
            Field::AllFrontmatter => Some(Value::Object(contents.all.clone())),
            Field::FilePath => Some(Value::String(self.file_path(candidate))),
            Field::AllFile => Some(Value::Object(vec![(
                "path".into(),
                Value::String(self.file_path(candidate)),
            )])),
            Field::Body(part) => Some(body(part)),
            Field::AllBody => Some(Value::Object(
                self.body.iter().map(|p: &BodyPart| (p.name().to_owned(), body(*p))).collect(),
            )),
            Field::Unknown => None,
        }
    }
}

impl Candidate {
    /// Orders by a field that comes from the path. Other fields are equal.
    fn compare(&self, other: &Self, field: Field, direction: Direction) -> Ordering {
        let [a, b] = [self, other].map(|candidate| match field {
            Field::Param(index) => candidate.param(index),
            Field::FilePath => Some(candidate.path.as_str()),
            _ => None,
        });
        crate::value::compare_present(a, b, direction, compare_str)
    }
}
