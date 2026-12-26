//! The text search of a query.

use crate::unicode::{compose, contains_word};
use crate::value::is_js_space;
use crate::Value;

/// The words and phrases of a search, which a document has to contain. The
/// default has no terms, and matches every document.
#[derive(Debug, Clone, Default)]
pub(crate) struct Search {
    terms: Vec<Term>,
}

/// A word or phrase in lower case, with a single space between its words.
#[derive(Debug, Clone, PartialEq)]
struct Term {
    text: String,
    /// The same text with its accents in NFC, to compare with params
    composed: String,
}

impl Search {
    /// Reads words, and phrases in double quotes. The error is a message for the
    /// user.
    pub fn parse(search: &str) -> Result<Self, String> {
        let fail = |problem| Err(format!("Invalid search. {problem}."));
        if search.matches('"').count() % 2 == 1 {
            return fail("A double quote is not closed");
        }
        let mut terms = vec![];
        for (i, part) in search.split('"').enumerate() {
            // Every second part is between two quotes
            if i % 2 == 0 {
                let words = part.split(is_js_space).filter(|word| !word.is_empty());
                terms.extend(words.map(Term::new));
            } else if part.chars().all(is_js_space) {
                return fail("A phrase between double quotes needs some text");
            } else {
                terms.push(Term::new(part));
            }
        }
        if terms.is_empty() {
            return fail("It needs at least one word");
        }
        Ok(Self { terms })
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Starts to look for the terms in a document.
    pub fn start(&self) -> Missing<'_> {
        Missing(self.terms.iter().collect())
    }
}

impl Term {
    fn new(text: &str) -> Self {
        Self {
            text: join_spaces(&text.to_lowercase()),
            composed: join_spaces(&compose(text).to_lowercase()),
        }
    }

    fn has_spaces(&self) -> bool {
        self.text.contains(' ')
    }
}

/// Puts a single space between the words of a text, so that a phrase also matches
/// where a line is wrapped. Whitespace at the ends is left out.
fn join_spaces(text: &str) -> String {
    let mut joined = String::with_capacity(text.len());
    for word in text.split(is_js_space).filter(|word| !word.is_empty()) {
        if !joined.is_empty() {
            joined.push(' ');
        }
        joined.push_str(word);
    }
    joined
}

/// The terms that have not been found yet in a document.
pub(crate) struct Missing<'a>(Vec<&'a Term>);

impl Missing<'_> {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn look_in(&mut self, text: &str) {
        self.remove(text, |term| &term.text);
    }

    /// Looks in a param, which must have composed accents.
    pub fn look_in_param(&mut self, param: &str) {
        self.remove(param, |term| &term.composed);
    }

    /// Looks in a frontmatter value, which can be text or a list of text.
    pub fn look_in_value(&mut self, value: &Value) {
        let items = match value {
            Value::Array(items) => items,
            value => std::slice::from_ref(value),
        };
        for item in items {
            if let Value::String(text) = item {
                self.look_in(text);
            }
        }
    }

    /// Removes the terms that are in a text. `form` returns the form of a term to
    /// look for.
    fn remove(&mut self, text: &str, form: impl Fn(&Term) -> &str) {
        if self.is_empty() {
            return;
        }
        let mut text = text.to_lowercase();
        // This cannot change whether a single word matches, so only phrases need it
        if self.0.iter().any(|term| term.has_spaces()) {
            text = join_spaces(&text);
        }
        self.0.retain(|term| !contains_word(&text, form(term)));
    }
}

#[cfg(test)]
mod tests {
    use super::Search;

    #[test]
    fn search_terms_use_contextual_lowercase() {
        for (text, expected) in [
            ("ÄBC", "äbc"),
            ("İ", "i\u{307}"),
            ("ΟΔΟΣ", "οδος"),
            ("ΣΑ Σ", "σα σ"),
        ] {
            let search = Search::parse(&format!("\"{text}\"")).unwrap();
            assert_eq!(search.terms[0].text, expected);
            let mut missing = search.start();
            missing.look_in(text);
            assert!(missing.is_empty(), "{text}");
        }
    }

    #[test]
    fn reads_words_and_phrases() {
        for (search, expected) in [
            ("door code", vec!["door", "code"]),
            (" Door\u{a0}\n\u{feff}CODE ", vec!["door", "code"]),
            ("\"Door  code\"", vec!["door code"]),
            ("\"\ndoor\u{a0}\t code \"", vec!["door code"]),
            ("a\"b c\"d", vec!["a", "b c", "d"]),
            ("\" a \"", vec!["a"]),
            // Not whitespace in JavaScript
            ("a\u{85}b", vec!["a\u{85}b"]),
        ] {
            let parsed = Search::parse(search).unwrap();
            let terms: Vec<&str> = parsed.terms.iter().map(|term| &*term.text).collect();
            assert_eq!(terms, expected, "{search:?}");
        }
    }

    #[test]
    fn errors_name_the_problem() {
        for (search, expected) in [
            ("", "at least one word"),
            (" \n", "at least one word"),
            ("\"\"", "needs some text"),
            ("a \" \"", "needs some text"),
            ("5\" pipe", "not closed"),
            ("\"a\" \"", "not closed"),
        ] {
            let error = Search::parse(search).unwrap_err();
            assert!(error.contains(expected), "{search:?} gave {error}");
        }
    }
}
