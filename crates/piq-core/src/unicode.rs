//! Accented letters in file names, and word boundaries.
//!
//! `é` can be one character, or an `e` and an accent. Programs on macOS often
//! save names in the second form, while people type the first. Both look the
//! same, so paths are matched in the first (NFC) form.

use memchr::memmem::Finder;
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
    let Some(first) = word.chars().next() else {
        return false;
    };
    let finder = Finder::new(word);
    let mut from = 0;
    while let Some(at) = finder.find(&text.as_bytes()[from..]) {
        let start = from + at;
        if is_word_boundary(text, start) && is_word_boundary(text, start + word.len()) {
            return true;
        }
        // The next occurrence can overlap this one
        from = start + first.len_utf8();
    }
    false
}

fn is_word_boundary(text: &str, at: usize) -> bool {
    // Marks belong to the character before them, so look past them to find it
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

/// Reports whether a character joins with its neighbours into a word. Two
/// characters side by side are in the same word when this is true of both. Han,
/// Hiragana, Katakana and Thai are written without spaces, so a word can end
/// anywhere beside them.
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
    use super::{compose, contains_word, joins_words};
    use std::borrow::Cow;

    #[test]
    fn composes_accents_and_reorders_combining_marks() {
        for (text, expected) in [
            ("cafe\u{301}", "café"),
            ("\u{1112}\u{1161}\u{11ab}", "한"),
            ("q\u{307}\u{323}", "q\u{323}\u{307}"),
            ("d\u{307}\u{323}", "\u{1e0d}\u{307}"),
            ("\u{958}", "\u{915}\u{93c}"),
        ] {
            assert_eq!(compose(text), expected);
        }
        for text in ["café", "plain"] {
            assert!(matches!(compose(text), Cow::Borrowed(_)));
        }
    }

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
    fn an_empty_word_never_matches() {
        assert!(!contains_word("", ""));
        assert!(!contains_word("a", ""));
    }

    #[test]
    fn tries_occurrences_that_overlap() {
        assert!(contains_word("xa a a", "a a"));
        assert!(!contains_word("xa ax", "a a"));
        assert!(contains_word("éa é", "é"));
    }
}
