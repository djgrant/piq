//! Reads the parts of a document that a query needs.

use super::candidate::Candidate;
use super::list::is_gone;
use crate::document::frontmatter::{
    self, find_fence, AllKeys, Fence, Visitor, MALFORMED, NOT_CLOSED,
};
use crate::document::markdown::{body_part, body_text};
use crate::plan::{Field, Key, Plan};
use crate::search::Missing;
use crate::{BodyPart, Constraint, Error, Value};
use std::fs::File;
use std::io::{self, Read};

/// Values read from a document.
#[derive(Default)]
pub struct Contents {
    /// One value for each of the plan's keys
    pub values: Vec<Option<Value>>,
    /// Every frontmatter field, when the query selects all of them
    pub all: Vec<(String, Value)>,
    pub body: String,
}

/// Frontmatter is usually shorter than this, so one read is enough.
const READ_SIZE: usize = 8192;

/// Finds the values of [`Plan::keys`], and stops at the first value that does
/// not match the constraints of its key.
struct PlanKeys<'a> {
    keys: &'a [Key],
    values: Vec<Option<Value>>,
    seen: Vec<bool>,
    remaining: usize,
    rejected: bool,
}

impl Visitor for PlanKeys<'_> {
    fn slot(&mut self, key: &str) -> Option<usize> {
        let slot = self
            .keys
            .iter()
            .position(|(k, _)| k == key)
            .filter(|i| !self.seen[*i])?;
        self.seen[slot] = true;
        Some(slot)
    }

    fn store(&mut self, slot: usize, value: Option<Value>) {
        if value.is_none() {
            // As if the key was not there, so a later one can still count
            self.seen[slot] = false;
            return;
        }
        self.remaining -= 1;
        self.rejected |= !accepts(&self.keys[slot].1, value.as_ref());
        self.values[slot] = value;
    }

    fn done(&self) -> bool {
        self.rejected || self.remaining == 0
    }
}

fn accepts(constraints: &[Constraint], value: Option<&Value>) -> bool {
    constraints.iter().all(|c| c.matches(value))
}

pub fn body_value(part: BodyPart, contents: &Contents) -> Value {
    body_part(part, &contents.body)
}

impl Plan {
    /// Reads one document. Returns `None` when the filter or the search rejects
    /// it, or when it was deleted after it was listed.
    pub(super) fn read(
        &self,
        candidate: &Candidate,
        buffer: &mut Vec<u8>,
    ) -> Result<Option<Contents>, Error> {
        buffer.clear();
        let Some(mut file) = self.open(candidate)? else {
            return Ok(None);
        };
        let mut contents = Contents::default();
        let mut missing = self.search.start();
        if self.reads_frontmatter() {
            let (start, end) = self.read_frontmatter(candidate, &mut file, buffer)?;
            let yaml = String::from_utf8_lossy(&buffer[start..end]);
            match self.parse_frontmatter(&yaml) {
                Some((values, all)) => (contents.values, contents.all) = (values, all),
                None => return Ok(None),
            }
            self.search_values(candidate, &yaml, &contents.all, &mut missing);
        }
        let keeps_body = self.selects_body() && !self.defers_bodies();
        if keeps_body || !missing.is_empty() {
            file.read_to_end(buffer)
                .map_err(|e| self.error(candidate, e))?;
            let body = body_text(buffer);
            missing.look_in(&body);
            if !missing.is_empty() {
                return Ok(None);
            }
            if keeps_body {
                contents.body = body;
            }
        }
        Ok(Some(contents))
    }

    /// Searches the params and the frontmatter. `all` has every frontmatter field
    /// when the query selects them. Otherwise, this parses them from `yaml`.
    fn search_values(
        &self,
        candidate: &Candidate,
        yaml: &str,
        all: &[(String, Value)],
        missing: &mut Missing,
    ) {
        for param in (0..self.pattern.params.len()).filter_map(|i| candidate.param(i)) {
            missing.look_in_param(param);
        }
        if missing.is_empty() {
            return;
        }
        let mut parsed = AllKeys::default();
        let fields = match self.select.contains(&Field::AllFrontmatter) {
            true => all,
            false => {
                frontmatter::parse(yaml, &mut parsed);
                &parsed.0
            }
        };
        for (_, value) in fields {
            missing.look_in_value(value);
        }
    }

    pub(super) fn read_body(
        &self,
        candidate: &Candidate,
        buffer: &mut Vec<u8>,
    ) -> Result<Option<String>, Error> {
        buffer.clear();
        let Some(mut file) = self.open(candidate)? else {
            return Ok(None);
        };
        file.read_to_end(buffer)
            .map_err(|e| self.error(candidate, e))?;
        Ok(Some(body_text(buffer)))
    }

    /// Returns the values of the plan's keys, and all fields if the query
    /// selects them. Returns `None` when the filter rejects the document.
    #[allow(clippy::type_complexity)]
    fn parse_frontmatter(&self, yaml: &str) -> Option<(Vec<Option<Value>>, Vec<(String, Value)>)> {
        let mut all = AllKeys::default();
        let values = if self.select.contains(&Field::AllFrontmatter) {
            frontmatter::parse(yaml, &mut all);
            let find = |key: &str| all.0.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
            self.keys.iter().map(|(key, _)| find(key)).collect()
        } else {
            let mut keys = PlanKeys {
                keys: &self.keys,
                values: vec![None; self.keys.len()],
                seen: vec![false; self.keys.len()],
                remaining: self.keys.len(),
                rejected: false,
            };
            frontmatter::parse(yaml, &mut keys);
            if keys.rejected {
                return None;
            }
            keys.values
        };
        let accepted = self
            .keys
            .iter()
            .zip(&values)
            .all(|((_, c), v)| accepts(c, v.as_ref()))
            && self
                .filter_groups
                .iter()
                .all(|group| group.matches(&|i, c| c.matches(values[i].as_ref())));
        accepted.then_some((values, all.0))
    }

    /// Reads until the closing fence is in the buffer, and returns the range
    /// of the text between the fences. The range is empty when the document has
    /// no frontmatter and only the search looks in it.
    fn read_frontmatter(
        &self,
        candidate: &Candidate,
        file: &mut File,
        buffer: &mut Vec<u8>,
    ) -> Result<(usize, usize), Error> {
        let fail = |message: &str| Err(self.error(candidate, message));
        loop {
            let searched = buffer.len();
            // Doubling keeps long frontmatter from needing many reads
            let read = read_more(file, buffer, READ_SIZE.max(searched))
                .map_err(|e| self.error(candidate, e))?;
            match find_fence(buffer, searched, read == 0) {
                Fence::Closed { start, end, .. } => return Ok((start, end)),
                Fence::Open if read > 0 => {}
                Fence::Open if !buffer.is_empty() => return fail(NOT_CLOSED),
                Fence::Open | Fence::Missing if self.needs_frontmatter() => {
                    return fail("missing YAML frontmatter block")
                }
                // A search also finds documents that have no fields
                Fence::Open | Fence::Missing => return Ok((0, 0)),
                Fence::Malformed => return fail(MALFORMED),
            }
        }
    }

    /// Returns `None` when the file no longer exists.
    fn open(&self, candidate: &Candidate) -> Result<Option<File>, Error> {
        match File::open(self.dir.join(&candidate.path)) {
            Ok(file) => Ok(Some(file)),
            Err(e) if is_gone(&e) => Ok(None),
            Err(e) => Err(self.error(candidate, e)),
        }
    }

    fn error(&self, candidate: &Candidate, message: impl std::fmt::Display) -> Error {
        Error::in_file(message, self.file_path(candidate))
    }
}

/// Appends up to `size` bytes to the buffer and returns how many were read.
fn read_more(file: &mut File, buffer: &mut Vec<u8>, size: usize) -> io::Result<usize> {
    let len = buffer.len();
    buffer.resize(len + size, 0);
    let read = file.read(&mut buffer[len..]);
    buffer.truncate(len + *read.as_ref().unwrap_or(&0));
    read
}
