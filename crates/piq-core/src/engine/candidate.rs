use crate::path_pattern::Captures;

/// A file whose path matches the pattern and the scan.
pub struct Candidate {
    /// Relative to the collection's base
    pub path: String,
    /// The path that the pattern matched, when its accents are in another form
    pub composed: Option<String>,
    pub captures: Captures,
}

impl Candidate {
    pub fn param(&self, index: usize) -> Option<&str> {
        let path = self.composed.as_ref().unwrap_or(&self.path);
        self.captures[index].map(|(start, end)| &path[start as usize..end as usize])
    }
}
