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

    /// Adds the documents from the index `start` on to `found.firsts`, except those
    /// with the same unique values as an earlier document.
    pub(super) fn find_firsts(&self, start: usize, candidates: &[Candidate], found: &mut Found) {
        for document in &found.documents[start..] {
            if crate::unique::admit(
                &mut found.seen,
                self.unique_key(document, candidates),
                self.per_group,
            ) {
                found.firsts.push(document.candidate);
            }
        }
    }

    /// Like [`Plan::read_documents`], for queries that are unique by path.
    ///
    /// Every batch reads the next files of each unique value that has no row yet. The
    /// first batch reads a single file for each value. Later batches read more, for
    /// the values whose files did not pass the filter or the search.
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
        // Indexes of candidates with their unique keys, in the order of the sort
        let mut unread: Vec<(usize, String)> = (start..candidates.len())
            .map(|i| (i, self.key_of(&candidates[i], &Contents::default())))
            .collect();

        let mut batch_size = needed - self.count(found);
        // Without a filter or a search, the first file of each value is its row, so
        // the rows that the offset leaves out are known without opening their files
        let mut skipped = self.offset.saturating_sub(self.count(found));
        if self.can_reject_documents() {
            batch_size = batch_size.max(FIRST_BATCH);
            skipped = 0;
        }
        let mut files_per_value = 1;
        loop {
            // Candidates are in the order of the sort, so a lower index is an earlier
            // row. Once there are enough rows, only files that sort before the last
            // of them can still change the result
            let mut firsts = found.firsts.clone();
            firsts.sort_unstable();
            let last = firsts.get(needed - 1).copied().unwrap_or(usize::MAX);
            unread.retain(|(i, key)| {
                *i < last && found.seen.get(key).copied().unwrap_or(0) < self.per_group
            });

            let mut picked: HashMap<String, usize> = HashMap::new();
            let mut batch = vec![];
            unread.retain(|(i, key)| {
                if batch.len() == batch_size {
                    return true;
                }
                let count = picked.entry(key.clone()).or_default();
                *count += 1;
                let remaining = self.per_group - found.seen.get(key).copied().unwrap_or(0);
                let is_picked = *count
                    <= if self.can_reject_documents() {
                        files_per_value
                    } else {
                        remaining
                    };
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
