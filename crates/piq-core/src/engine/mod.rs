//! Query execution.
//!
//! Files are listed, matched against the path pattern, read and filtered,
//! then sorted and limited. A directory is not listed when the scan rules out
//! the params in its path. Two rules keep the number of opened files low:
//!
//! - Files are not opened when the path has everything the query needs.
//! - With a limit, and when the leading sort keys come from the path, files
//!   are read in sort order and reading stops once the result is complete.
//!
//! The result is complete when there are enough rows for the offset and the
//! limit together. Files that the offset leaves out are not opened when their
//! paths are enough to decide which files those are.
//!
//! When the first sort key is a directory name, such as `{year}`, directories
//! are also listed in that order, and only until the result is complete.
//!
//! When group fields and sort keys come from paths, the engine can skip
//! remaining files for each group that reaches its limit.

mod candidate;
mod group;
mod list;
mod parallel;
mod read;

use crate::path_pattern::Segment;
use crate::plan::{Condition, Field, Plan};
use crate::unicode::{compose, is_composed};
use crate::value::{compare, compare_present, compare_str};
use crate::{BodyPart, Direction, Error, Rows, Value};
use candidate::Candidate;
use list::{Dir, Rules};
use parallel::parallel_map;
use read::Contents;
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Work done and time taken by a query.
#[derive(Debug, Default, Clone)]
pub struct Stats {
    /// Files whose names the pattern may match, in the directories that were
    /// listed
    pub listed: usize,
    /// Times the entries of a directory were read
    pub dirs_listed: usize,
    /// Times a file was opened
    pub opened: usize,
    pub bytes_read: usize,
    pub list_time: Duration,
    pub match_time: Duration,
    pub read_time: Duration,
    /// Time spent sorting, loading deferred bodies and building rows
    pub finish_time: Duration,
}

/// A document that passed the filter and the search.
struct Document {
    /// Index into the candidates
    candidate: usize,
    contents: Contents,
}

/// The documents that a query has found so far.
#[derive(Default)]
struct Found {
    documents: Vec<Document>,
    /// The keys of the documents in `firsts`, from [`Plan::group_key`]
    seen: HashMap<String, usize>,
    /// The candidates kept so far for each group, in the
    /// order they were found. Stays empty when the query has no group fields, or when
    /// every file has to be read to know the first rows
    firsts: Vec<usize>,
}

/// Directories that are still to be listed.
struct Listing<'a> {
    /// In reverse order
    dirs: Vec<Dir>,
    /// How many pattern segments the directories match
    depth: usize,
    rules: Rules<'a>,
}

/// The fewest files to read before checking whether the limit is met.
const FIRST_BATCH: usize = 16;

impl Plan {
    pub fn run(&self) -> Result<Rows, Error> {
        self.run_with_stats().map(|(rows, _)| rows)
    }

    pub fn run_with_stats(&self) -> Result<(Rows, Stats), Error> {
        if let Some(result) = self.try_run()? {
            return Ok(result);
        }
        // Another document may have to take the deleted one's place. Reading
        // each file only once cannot fail in this way
        let plan = Self {
            may_defer_bodies: false,
            ..self.clone()
        };
        Ok(plan.try_run()?.expect("only deferred bodies can be gone"))
    }

    /// Returns `None` when a document was deleted before its deferred body was
    /// read.
    fn try_run(&self) -> Result<Option<(Rows, Stats)>, Error> {
        let mut stats = Stats::default();
        let mut clock = Instant::now();
        let mut lap = || std::mem::replace(&mut clock, Instant::now()).elapsed();

        let mut candidates: Vec<Candidate> = vec![];
        let mut found = Found::default();
        let mut listing = self.start_listing(&mut stats)?;
        if let Some(summary) = self.summary.as_ref().filter(|s| s.zero_limit()) {
            return Ok(Some((summary.groups().finish()?, stats)));
        }
        let mut groups = self.summary.as_ref().map(|s| s.groups());
        let mut batch = 1;
        while !listing.dirs.is_empty() {
            let listed = self.list(&mut listing, batch)?;
            let paths = listed.files;
            stats.listed += paths.len();
            stats.dirs_listed += listed.dirs;
            stats.list_time += lap();

            if let Some(count) = groups.as_mut().and_then(|g| g.global_count()) {
                if !self.reads_files() {
                    *count += paths.into_iter().filter_map(|p| self.match_path(p)).count();
                    stats.match_time += lap();
                    batch *= 4;
                    continue;
                }
            }
            let start = candidates.len();
            candidates.extend(paths.into_iter().filter_map(|path| self.match_path(path)));
            stats.match_time += lap();

            if let Some(groups) = &mut groups {
                for chunk in candidates.chunks_mut(512) {
                    self.read_documents(chunk, 0, &mut found, &mut stats)?;
                    if let Some(count) = groups.global_count() {
                        *count += found.documents.len();
                        found.documents.clear();
                        continue;
                    }
                    for doc in found.documents.drain(..) {
                        groups
                            .push(|i| {
                                self.value(self.select[i], &chunk[doc.candidate], &doc.contents)
                            })
                            .map_err(|e| {
                                Error::in_file(e.message, self.file_path(&chunk[doc.candidate]))
                            })?;
                    }
                }
                candidates.clear();
                stats.read_time += lap();
                batch *= 4;
                continue;
            }
            match self.can_limit_by_path() {
                true => self.read_firsts(&mut candidates, start, &mut found, &mut stats)?,
                false => self.read_documents(&mut candidates, start, &mut found, &mut stats)?,
            }
            stats.read_time += lap();
            if self
                .needed()
                .is_some_and(|needed| self.count(&found) >= needed)
            {
                // Documents in later directories sort after all of these
                break;
            }
            batch *= 4;
        }
        if let Some(groups) = groups {
            let rows = groups.finish()?;
            stats.finish_time = lap();
            return Ok(Some((rows, stats)));
        }
        // Without sort keys, this puts documents in path order
        let mut documents = found.documents;
        documents.sort_unstable_by(|a, b| self.compare_documents(a, b, &candidates));
        if !self.limit_fields.is_empty() {
            let mut seen = HashMap::new();
            documents.retain(|document| {
                crate::group::admit(
                    &mut seen,
                    self.group_key(document, &candidates),
                    self.per_group,
                )
            });
        }
        documents.truncate(self.needed().unwrap_or(usize::MAX));
        documents.drain(..self.offset.min(documents.len()));
        if self.defers_bodies() {
            let bodies = parallel_map(&documents, self.threads, 8, Vec::new, |buffer, document| {
                let body = self.read_body(&candidates[document.candidate], buffer);
                (body, buffer.len())
            });
            stats.opened += documents.len();
            for (document, (body, bytes)) in documents.iter_mut().zip(bodies) {
                stats.bytes_read += bytes;
                let Some(body) = body? else { return Ok(None) };
                document.contents.body = body;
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
        Ok(Some((
            Rows {
                columns: self.columns.clone(),
                rows,
            },
            stats,
        )))
    }

    /// Finds the directories to start listing from. There is usually just the
    /// base. When the first sort key is a directory's name, there is an entry
    /// for each of those directories, in sort order.
    fn start_listing(&self, stats: &mut Stats) -> Result<Listing<'_>, Error> {
        // An absent base is most likely a typo, so it is an error. Absent
        // subdirectories only mean that no file matches
        std::fs::read_dir(&self.dir).map_err(|e| list::list_error(&self.dir, e))?;

        let mut exact = vec![None; self.pattern.params.len()];
        let mut required = vec![false; self.pattern.params.len()];
        for condition in &self.scan {
            // A test in a group does not always have to match, so it cannot
            // limit which directories are listed here
            let Condition::Test(index, constraint) = condition else {
                continue;
            };
            required[*index] |= !constraint.matches_param(None);
            if let Some(value) = constraint.exact_str() {
                exact[*index] = Some(value.to_owned());
            }
        }
        let variants = self.pattern.variants(&exact, &required);
        let rules = Rules::new(&self.pattern, variants, &self.scan);

        if let Some((parent, depth, direction)) = self.sorted_level(&rules.variants, &exact) {
            let names = list::list_dir_names(&self.dir.join(&parent));
            stats.dirs_listed += usize::from(names.is_ok());
            // Two directories can have the same name in different forms, and
            // then their documents sort together
            let names = names.ok().filter(|n| n.iter().all(|n| is_composed(n)));
            if let Some(mut names) = names {
                // The next directory to list is taken from the end
                names.sort_unstable_by(|a, b| {
                    compare_present(Some(b), Some(a), direction, |a, b| compare_str(a, b))
                });
                let dirs = names
                    .iter()
                    .map(|name| Dir::new(format!("{parent}{name}/"), &rules.variants));
                return Ok(Listing {
                    dirs: dirs.collect(),
                    depth: depth + 1,
                    rules,
                });
            }
        }
        Ok(Listing {
            dirs: vec![Dir::new(String::new(), &rules.variants)],
            depth: 0,
            rules,
        })
    }

    /// Finds the pattern segment that the first sort key names, when listing
    /// its directories in order can avoid listing some of them. Returns the
    /// path above it, its depth and the direction.
    fn sorted_level(
        &self,
        variants: &[Vec<Segment>],
        exact: &[Option<String>],
    ) -> Option<(String, usize, Direction)> {
        self.limit?;
        let (Field::Param(param), direction) = *self.sort.first()? else {
            return None;
        };
        let [segments] = variants else { return None };
        // The segments above must be known, and the param must be the whole
        // name of a directory
        let depth = segments
            .iter()
            .position(|segment| segment.known().is_none())?;
        let is_param = exact.iter().position(Option::is_none) == Some(param);
        if !is_param || !segments[depth].is_any() || depth + 1 == segments.len() {
            return None;
        }
        // Only names from the pattern are safe to open without a lookup
        let above = segments[..depth]
            .iter()
            .map(|s| Some(format!("{}/", s.literal()?)));
        Some((above.collect::<Option<String>>()?, depth, direction))
    }

    /// Lists files below the next `batch` directories.
    fn list(&self, listing: &mut Listing<'_>, batch: usize) -> Result<list::Listed, Error> {
        let mut next = listing
            .dirs
            .split_off(listing.dirs.len().saturating_sub(batch));
        // Directories that the scan rules out still count towards the batch.
        // Otherwise, the batch could reach a later directory that cannot be read,
        // and the query would fail although it does not need that directory
        next.retain(|dir| listing.rules.accepts(listing.depth, &dir.path));
        list::list_files(&self.dir, next, listing.depth, &listing.rules, self.threads)
    }

    fn match_path(&self, path: String) -> Option<Candidate> {
        let composed = match compose(&path) {
            Cow::Borrowed(_) => None,
            Cow::Owned(composed) => Some(composed),
        };
        let captures = self.pattern.captures(composed.as_ref().unwrap_or(&path))?;
        let candidate = Candidate {
            path,
            composed,
            captures,
        };
        self.scan
            .iter()
            .all(|condition| condition.matches(&|i, c| c.matches_param(candidate.param(i))))
            .then_some(candidate)
    }

    /// Reads the candidates from `start` onwards, and adds those that pass the
    /// filter and the search to `found`. This reorders the candidates that it
    /// reads.
    fn read_documents(
        &self,
        candidates: &mut [Candidate],
        mut start: usize,
        found: &mut Found,
        stats: &mut Stats,
    ) -> Result<(), Error> {
        let path_keys = self.leading_path_keys();
        let can_stop_early = path_keys > 0 || self.sort.is_empty();
        let needed = self.needed();
        let mut size = match needed {
            Some(0) => return Ok(()),
            Some(needed) if can_stop_early => {
                needed.saturating_sub(self.count(found)).max(FIRST_BATCH)
            }
            _ => candidates.len(),
        };
        // When there is no filter or search, and every sort key comes from the
        // path, the rows that the offset leaves out are known without opening
        // their files. Queries with group fields only get here when those fields
        // or the sort need the files
        let paths_decide = path_keys == self.sort.len() && self.limit_fields.is_empty();
        let unread = match paths_decide && !self.can_reject_documents() {
            true => self.offset,
            false => 0,
        };

        while start < candidates.len() {
            let end = start.saturating_add(size).min(candidates.len());
            let skipped = unread
                .saturating_sub(found.documents.len())
                .min(end - start);
            if (needed.is_some() && can_stop_early) || skipped > 0 {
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

            let read_from = match self.reads_files() {
                true => start + skipped,
                false => end,
            };
            let new = found.documents.len();
            found
                .documents
                .extend((start..read_from).map(|candidate| Document {
                    candidate,
                    contents: Contents::default(),
                }));
            let batch: Vec<usize> = (read_from..end).collect();
            self.read_batch(&batch, candidates, &mut found.documents, stats)?;
            if needed.is_some() && can_stop_early && !self.limit_fields.is_empty() {
                self.find_firsts(new, candidates, found);
            }

            if let Some(needed) = needed.filter(|n| can_stop_early && self.count(found) >= *n) {
                // Later sort keys can still reorder files that tie on the path
                // keys, so the whole tied group must be read
                let last_needed = match self.limit_fields.is_empty() {
                    true => found.documents[needed - 1].candidate,
                    false => found.firsts[needed - 1],
                };
                let last_kept = &candidates[last_needed];
                let group_done = path_keys == self.sort.len()
                    || self
                        .compare_path_keys(last_kept, &candidates[end - 1], path_keys)
                        .is_ne();
                if group_done {
                    break;
                }
            }
            start = end;
            size = size.saturating_mul(4);
        }
        Ok(())
    }

    /// Reads the candidates with these indexes, and adds those that pass the
    /// filter and the search to `documents`, in the same order.
    fn read_batch(
        &self,
        batch: &[usize],
        candidates: &[Candidate],
        documents: &mut Vec<Document>,
        stats: &mut Stats,
    ) -> Result<(), Error> {
        stats.opened += batch.len();
        let read = parallel_map(batch, self.threads, 16, Vec::new, |buffer, candidate| {
            let contents = self.read(&candidates[*candidate], buffer);
            (contents, buffer.len())
        });
        for (&candidate, (contents, bytes)) in batch.iter().zip(read) {
            stats.bytes_read += bytes;
            if let Some(contents) = contents? {
                documents.push(Document {
                    candidate,
                    contents,
                });
            }
        }
        Ok(())
    }

    /// Returns how many rows the documents give, before the offset and the limit.
    fn count(&self, found: &Found) -> usize {
        match self.limit_fields.is_empty() {
            true => found.documents.len(),
            false => found.firsts.len(),
        }
    }

    /// Returns how many rows to find before the result is complete. This includes
    /// the rows that the offset leaves out. `None` means every row.
    fn needed(&self) -> Option<usize> {
        match self.limit? {
            0 => Some(0),
            limit => Some(limit.saturating_add(self.offset)),
        }
    }

    /// Returns whether a file has to be read to know that it matches.
    fn can_reject_documents(&self) -> bool {
        !self.search.is_empty()
            || !self.filter_groups.is_empty()
            || self.keys.iter().any(|(_, tests)| !tests.is_empty())
    }

    fn selects_body(&self) -> bool {
        let sort = self.sort.iter().map(|(field, _)| field);
        self.select
            .iter()
            .chain(sort)
            .chain(&self.limit_fields)
            .any(|f| matches!(f, Field::Body(_) | Field::AllBody))
    }

    /// With a limit or group fields, most documents that are read may be dropped,
    /// so bodies wait until the final rows are known. Reading each file once is
    /// cheaper when most of the documents that are read become rows.
    fn defers_bodies(&self) -> bool {
        let sort = self.sort.iter().map(|(field, _)| field);
        let needs_body = |field: &Field| matches!(field, Field::Body(_));
        let drops_documents = match self.can_limit_by_path() {
            // Without a filter or a search, `read_firsts` only opens files of rows
            true => self.limit.is_some() && self.can_reject_documents(),
            false => self.limit.is_some() || !self.limit_fields.is_empty(),
        };
        self.may_defer_bodies
            && drops_documents
            && self.selects_body()
            && !sort.chain(&self.limit_fields).any(needs_body)
    }

    /// Returns whether the filter, the sort, the group fields or the selection
    /// use frontmatter.
    fn needs_frontmatter(&self) -> bool {
        !self.keys.is_empty() || self.select.contains(&Field::AllFrontmatter)
    }

    fn reads_frontmatter(&self) -> bool {
        self.needs_frontmatter() || !self.search.is_empty()
    }

    fn reads_files(&self) -> bool {
        self.reads_frontmatter() || (self.selects_body() && !self.defers_bodies())
    }

    /// Counts the leading sort keys that are known without opening files.
    fn leading_path_keys(&self) -> usize {
        self.sort
            .iter()
            .take_while(|(field, _)| is_path_key(field))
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
                    let [a, b] =
                        [(a, ca), (b, cb)].map(|(d, c)| self.value(*field, c, &d.contents));
                    compare(a.as_ref(), b.as_ref(), *direction)
                }
                field => ca.compare(cb, *field, *direction),
            })
            .find(|order| order.is_ne())
            .unwrap_or_else(|| compare_str(&ca.path, &cb.path))
    }

    /// Returns the path to show for a file. It uses `/` on every platform, as
    /// path patterns do.
    fn file_path(&self, candidate: &Candidate) -> String {
        let base = if cfg!(windows) {
            self.base.replace('\\', "/")
        } else {
            self.base.to_owned()
        };
        let base = base.trim_end_matches('/');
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
                self.body
                    .iter()
                    .map(|p: &BodyPart| (p.name().to_owned(), body(*p)))
                    .collect(),
            )),
            Field::Unknown => None,
        }
    }
}

/// Returns whether a field is known without opening files.
fn is_path_key(field: &Field) -> bool {
    matches!(field, Field::Param(_) | Field::FilePath | Field::Unknown)
}

impl Candidate {
    /// Orders by a field that comes from the path. Other fields are equal.
    fn compare(&self, other: &Self, field: Field, direction: Direction) -> Ordering {
        let [a, b] = [self, other].map(|candidate| match field {
            Field::Param(index) => candidate.param(index),
            Field::FilePath => Some(candidate.path.as_str()),
            _ => None,
        });
        compare_present(a, b, direction, compare_str)
    }
}
