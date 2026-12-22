//! Limits the number of matching documents per group.

use super::candidate::Candidate;
use super::read::Contents;
use super::{is_path_key, Document, Found, Stats, FIRST_BATCH};
use crate::group::group_key;
use crate::plan::Plan;
use crate::value::compare_str;
use crate::Error;
use std::collections::HashMap;

impl Plan {
    /// Returns whether the paths are enough to group the files by their group
    /// values, and to put each group in order.
    pub(super) fn can_limit_by_path(&self) -> bool {
        !self.limit_fields.is_empty()
            && self.limit_fields.iter().all(is_path_key)
            && self.leading_path_keys() == self.sort.len()
    }

    /// Returns a text that identifies a document's values in the group fields.
    pub(super) fn group_key(&self, document: &Document, candidates: &[Candidate]) -> String {
        self.key_of(&candidates[document.candidate], &document.contents)
    }

    fn key_of(&self, candidate: &Candidate, contents: &Contents) -> String {
        let values = self.limit_fields.iter();
        group_key(values.map(|field| self.value(*field, candidate, contents)))
    }

    /// Adds the documents from the index `start` on to `found.firsts`, except those
    /// from groups that have reached their limit.
    pub(super) fn find_firsts(&self, start: usize, candidates: &[Candidate], found: &mut Found) {
        for document in &found.documents[start..] {
            if crate::group::admit(
                &mut found.seen,
                self.group_key(document, candidates),
                self.per_group,
            ) {
                found.firsts.push(document.candidate);
            }
        }
    }

    /// Like [`Plan::read_documents`], for queries that are limited by path.
    ///
    /// Start with the requested number per group and grow batches when filters reject files.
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
        // Indexes of candidates with their group keys, in the order of the sort
        let mut unread: Vec<(usize, String)> = (start..candidates.len())
            .map(|i| (i, self.key_of(&candidates[i], &Contents::default())))
            .collect();

        let mut batch_size = needed - self.count(found);
        // Without a filter or search, the offset can skip unopened files.
        let mut skipped = self.offset.saturating_sub(self.count(found));
        if self.can_reject_documents() {
            batch_size = batch_size.max(FIRST_BATCH);
            skipped = 0;
        }
        let mut files_per_value = self.per_group;
        loop {
            // Candidates are in the order of the sort, so a lower index is an earlier
            // row. Once there are enough rows, only files that sort before the last
            // of them can still change the result
            let last = if found.firsts.len() >= needed {
                *found.firsts.select_nth_unstable(needed - 1).1
            } else {
                usize::MAX
            };
            unread.retain(|(i, key)| {
                *i < last && found.seen.get(key).copied().unwrap_or(0) < self.per_group
            });

            let mut picked: HashMap<String, usize> = HashMap::new();
            let mut batch = vec![];
            unread.retain(|(i, key)| {
                if batch.len() == batch_size {
                    return true;
                }
                let count = match picked.get_mut(key) {
                    Some(count) => count,
                    None => picked.entry(key.clone()).or_default(),
                };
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
            files_per_value = files_per_value.saturating_mul(4);
        }
    }
}
