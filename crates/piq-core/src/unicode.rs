//! Accented letters in file names.
//!
//! `é` can be one character, or an `e` and an accent. Programs on macOS often
//! save names in the second form, while people type the first. Both look the
//! same, so paths are matched in the first (NFC) form.

use std::borrow::Cow;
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
