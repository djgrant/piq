//! Finds the first document for each value of the unique fields.

use super::candidate::Candidate;
use super::read::Contents;
use super::{is_path_key, Document, Found, Stats, FIRST_BATCH};
use crate::plan::Plan;
use crate::unique::unique_key;
use crate::value::compare_str;
use crate::Error;
use std::collections::HashMap;

/// The files that have the same values in the unique fields.
#[derive(Default)]
struct Group {
    /// Whether the first row is known, so that the other files are not needed
    done: bool,
    /// How many files are in the current batch
    picked: usize,
}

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

    /// Like [`Plan::read_documents`], for queries that are unique by path. Each
    /// document that it adds is the first with its unique values.
    ///
    /// Every batch takes the next files of each group that has no row yet. At first
    /// this is a single file, and more when the filter or the search rejects it.
    pub(super) fn read_firsts(
        &self,
        candidates: &mut [Candidate],
        start: usize,
        found: &mut Found,
        stats: &mut Stats,
    ) -> Result<(), Error> {
        let missing = match self.needed() {
            Some(0) => return Ok(()),
            needed => needed.map(|needed| needed - found.documents.len()),
        };
        candidates[start..].sort_unstable_by(|a, b| {
            self.compare_path_keys(a, b, self.sort.len())
                .then_with(|| compare_str(&a.path, &b.path))
        });
        let mut indexes: HashMap<String, usize> = HashMap::new();
        // Pairs of a candidate and its group, in the order of the sort
        let mut unread: Vec<(usize, usize)> = vec![];
        for (i, candidate) in candidates.iter().enumerate().skip(start) {
            let key = self.key_of(candidate, &Contents::default());
            if !found.seen.contains(&key) {
                let next = indexes.len();
                unread.push((i, *indexes.entry(key).or_insert(next)));
            }
        }
        let mut groups: Vec<Group> = vec![];
        groups.resize_with(indexes.len(), Group::default);

        let can_reject = self.can_reject_documents();
        let mut batch_size = match missing {
            None => usize::MAX,
            Some(missing) if can_reject => missing.max(FIRST_BATCH),
            Some(missing) => missing,
        };
        let mut group_size = 1;
        // The rows that the offset leaves out do not need their files, when the
        // first file of each group is certain to be its row
        let mut skipped = match can_reject {
            true => 0,
            false => self.offset.saturating_sub(found.documents.len()),
        };
        // The candidates that are the first of their group
        let mut firsts: Vec<usize> = vec![];
        loop {
            // Once there are enough rows, only files that sort before the last of
            // them can still change the result
            firsts.sort_unstable();
            let last = missing.and_then(|missing| firsts.get(missing - 1));
            let last = last.copied().unwrap_or(usize::MAX);
            groups.iter_mut().for_each(|group| group.picked = 0);
            let mut batch = vec![];
            unread.retain(|&(candidate, index)| {
                let group = &mut groups[index];
                if group.done || candidate > last {
                    return false;
                }
                let is_picked = batch.len() < batch_size && group.picked < group_size;
                if is_picked {
                    group.picked += 1;
                    batch.push((candidate, index));
                }
                !is_picked
            });
            if batch.is_empty() {
                break;
            }

            let read_from = match self.reads_files() {
                true => skipped.min(batch.len()),
                false => batch.len(),
            };
            skipped = 0;
            let to_read: Vec<usize> = batch[read_from..].iter().map(|(i, _)| *i).collect();
            let mut read: Vec<Document> = batch[..read_from]
                .iter()
                .map(|(candidate, _)| Document {
                    candidate: *candidate,
                    contents: Contents::default(),
                })
                .collect();
            self.read_batch(&to_read, candidates, &mut read, stats)?;

            // The documents have the order of the batch, without those that were
            // rejected
            let mut batch = batch.into_iter();
            for document in read {
                let is_same = |(candidate, _): &(usize, usize)| *candidate == document.candidate;
                let (_, index) = batch.find(is_same).expect("it was in the batch");
                if !std::mem::replace(&mut groups[index].done, true) {
                    firsts.push(document.candidate);
                    found.firsts.push(found.documents.len());
                    found.documents.push(document);
                }
            }
            batch_size = batch_size.saturating_mul(4);
            group_size = group_size.saturating_mul(4);
        }
        let done = indexes.into_iter().filter(|(_, index)| groups[*index].done);
        found.seen.extend(done.map(|(key, _)| key));
        Ok(())
    }
}
