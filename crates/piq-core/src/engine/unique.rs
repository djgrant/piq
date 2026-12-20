//! Finds the first document for each value of the unique fields.

use super::candidate::Candidate;
use super::read::Contents;
use super::{is_path_key, Document, Found, Stats, FIRST_BATCH};
use crate::plan::Plan;
use crate::unique::unique_key;
use crate::value::compare_str;
use crate::Error;
use std::collections::HashMap;

impl Plan {
    /// Returns whether the paths are enough to group the files by their unique
    /// values, and to put each group in order.
    pub(super) fn is_unique_by_path(&self) -> bool {
        !self.unique.is_empty()
            && self.unique.iter().all(is_path_key)
            && self.leading_path_keys() == self.sort.len()
    }

    /// Returns a text that identifies a document's values in the unique fields.
    pub(super) fn unique_key(&self, document: &Document, candidates: &[Candidate]) -> String {
        self.key_of(&candidates[document.candidate], &document.contents)
    }

    fn key_of(&self, candidate: &Candidate, contents: &Contents) -> String {
        let values = self.unique.iter();
        unique_key(values.map(|field| self.value(*field, candidate, contents)))
    }

    /// Looks for documents with new unique values, from the index `start` on.
    pub(super) fn find_firsts(&self, start: usize, candidates: &[Candidate], found: &mut Found) {
        for (i, document) in found.documents.iter().enumerate().skip(start) {
            if found.seen.insert(self.unique_key(document, candidates)) {
                found.firsts.push(i);
            }
        }
    }

    /// Like [`Plan::read_documents`], for queries that are unique by path.
    ///
    /// Every batch takes the next files of each value that has no row yet. At first
    /// this is a single file, and more when the filter or the search rejects it.
    pub(super) fn read_firsts(
        &self,
        candidates: &mut [Candidate],
        start: usize,
        found: &mut Found,
        stats: &mut Stats,
    ) -> Result<(), Error> {
        let needed = self.needed().unwrap_or(usize::MAX);
        if needed == 0 {
            return Ok(());
        }
        candidates[start..].sort_unstable_by(|a, b| {
            self.compare_path_keys(a, b, self.sort.len())
                .then_with(|| compare_str(&a.path, &b.path))
        });
        // Candidates with their unique values, in the order of the sort
        let mut unread: Vec<(usize, String)> = (start..candidates.len())
            .map(|i| (i, self.key_of(&candidates[i], &Contents::default())))
            .collect();

        let mut batch_size = needed - self.count(found);
        // The rows that the offset leaves out do not need their files, when the
        // first file of each value is certain to be its row
        let mut skipped = self.offset.saturating_sub(self.count(found));
        if self.can_reject_documents() {
            batch_size = batch_size.max(FIRST_BATCH);
            skipped = 0;
        }
        let mut files_per_value = 1;
        loop {
            // Once there are enough rows, only files that sort before the last of
            // them can still change the result
            let mut firsts: Vec<usize> = found
                .firsts
                .iter()
                .map(|i| found.documents[*i].candidate)
                .collect();
            firsts.sort_unstable();
            let last = firsts.get(needed - 1).copied().unwrap_or(usize::MAX);
            unread.retain(|(i, key)| *i < last && !found.seen.contains(key));

            let mut picked: HashMap<String, usize> = HashMap::new();
            let mut batch = vec![];
            unread.retain(|(i, key)| {
                if batch.len() == batch_size {
                    return true;
                }
                let count = picked.entry(key.clone()).or_default();
                *count += 1;
                let is_picked = *count <= files_per_value;
                if is_picked {
                    batch.push(*i);
                }
                !is_picked
            });
            if batch.is_empty() {
                return Ok(());
            }

            let read_from = match self.reads_files() {
                true => skipped.min(batch.len()),
                false => batch.len(),
            };
            skipped = 0;
            let new = found.documents.len();
            let unopened = batch[..read_from].iter().map(|candidate| Document {
                candidate: *candidate,
                contents: Contents::default(),
            });
            found.documents.extend(unopened);
            self.read_batch(&batch[read_from..], candidates, &mut found.documents, stats)?;
            self.find_firsts(new, candidates, found);
            batch_size = batch_size.saturating_mul(4);
            files_per_value *= 4;
        }
    }
}
