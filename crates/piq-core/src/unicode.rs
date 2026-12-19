//! Accented letters in file names, and the ends of words.
//!
//! `é` can be one character, or an `e` and an accent. Programs on macOS often
//! save names in the second form, while people type the first. Both look the
//! same, so paths are matched in the first (NFC) form.

use regex::Regex;
use std::borrow::Cow;
use std::sync::LazyLock;
use unicode_normalization::{is_nfc, UnicodeNormalization};

pub fn is_composed(text: &str) -> bool {
    text.is_ascii() || is_nfc(text)
}

pub fn compose(text: &str) -> Cow<'_, str> {
    if is_composed(text) {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(text.nfc().collect())
    }
}

/// Reports whether the text contains a word or phrase that does not start or
/// end inside another word.
pub fn contains_word(text: &str, word: &str) -> bool {
    let mut from = 0;
    while let Some(found) = text[from..].find(word) {
        let start = from + found;
        if is_word_boundary(text, start) && is_word_boundary(text, start + word.len()) {
            return true;
        }
        // Occurrences can overlap, so the search moves by one character
        let Some(first) = text[start..].chars().next() else {
            return false;
        };
        from = start + first.len_utf8();
    }
    false
}

fn is_word_boundary(text: &str, at: usize) -> bool {
    let base = text[..at].chars().rev().find(|c| !is_mark(*c));
    let Some(after) = text[at..].chars().next() else {
        return true;
    };
    !(base.is_some_and(joins_words) && (is_mark(after) || joins_words(after)))
}

/// Reports whether a character changes the one before it, such as an accent.
fn is_mark(c: char) -> bool {
    static MARK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\p{M}").expect("the pattern is valid"));
    !c.is_ascii() && MARK.is_match(c.encode_utf8(&mut [0; 4]))
}

/// Reports whether a character belongs to the same word as a character like it
/// beside it. Han, Hiragana, Katakana and Thai are written without spaces, so
/// a word can end anywhere beside them.
fn joins_words(c: char) -> bool {
    static JOINS_WORDS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"[\p{L}\p{N}--\p{scx=Han}--\p{scx=Hiragana}--\p{scx=Katakana}--\p{scx=Thai}]")
            .expect("the pattern is valid")
    });
    if c.is_ascii() {
        return c.is_ascii_alphanumeric();
    }
    JOINS_WORDS.is_match(c.encode_utf8(&mut [0; 4]))
}

#[cfg(test)]
mod tests {
    use super::{contains_word, joins_words};

    #[test]
    fn knows_which_characters_join_words() {
        for c in ['a', 'Z', '7', 'é', 'ß', 'я', 'ع', 'क', '한', '½', '１'] {
            assert!(joins_words(c), "{c:?}");
        }
        for c in [' ', '_', '\'', '-', '🎉', '日', 'の', 'カ', 'ー', 'ไ'] {
            assert!(!joins_words(c), "{c:?}");
        }
    }

    #[test]
    fn marks_belong_to_the_character_before_them() {
        assert!(!contains_word("cafe\u{301}", "cafe"));
        assert!(!contains_word("e\u{301}a", "a"));
        assert!(contains_word("❤\u{fe0f}sale", "sale"));
        assert!(contains_word("ハ\u{309a}", "ハ"));
    }

    #[test]
    fn tries_occurrences_that_overlap() {
        assert!(contains_word("xa a a", "a a"));
        assert!(!contains_word("xa ax", "a a"));
        assert!(contains_word("éa é", "é"));
    }
}
