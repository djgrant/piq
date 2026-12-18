use crate::path_pattern::Captures;

/// A file whose path matches the pattern and the scan.
pub struct Candidate {
    /// Relative to the collection's base
    pub path: String,
    pub captures: Captures,
}

impl Candidate {
    pub fn param(&self, index: usize) -> Option<&str> {
        self.captures[index].map(|(start, end)| &self.path[start as usize..end as usize])
    }
}
