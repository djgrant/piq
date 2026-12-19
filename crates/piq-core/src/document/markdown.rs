//! Body parsing. The HTML conversion covers common markdown only.

use super::frontmatter::{find_fence, Fence};
use crate::value::js_trim;
use crate::{BodyPart, Value};
use regex::{Captures, Regex};
use std::borrow::Cow;
use std::sync::LazyLock;

/// Returns the text after the frontmatter, without leading blank lines.
pub fn body_text(file: &[u8]) -> Cow<'_, str> {
    let start = match find_fence(file, 0) {
        Fence::Closed { body, .. } => body,
        _ if file.starts_with(b"\xef\xbb\xbf") => 3,
        _ => 0,
    };
    let blank = |text: &str| text.len() - text.trim_start_matches(['\r', '\n']).len();
    match String::from_utf8_lossy(&file[start..]) {
        Cow::Borrowed(text) => Cow::Borrowed(&text[blank(text)..]),
        Cow::Owned(text) => Cow::Owned(text[blank(&text)..].to_owned()),
    }
}

pub fn body_part(part: BodyPart, text: &str) -> Value {
    match part {
        BodyPart::Raw => Value::String(text.to_owned()),
        BodyPart::Html => Value::String(to_html(text)),
        BodyPart::Headings => Value::Array(headings(text)),
    }
}

fn headings(text: &str) -> Vec<Value> {
    static HEADING: LazyLock<Regex> = LazyLock::new(|| regex(r"^(#{1,6})\s+(.+)$"));
    HEADING
        .captures_iter(text)
        .map(|found| {
            let title = js_trim(&found[2]);
            Value::Object(vec![
                ("depth".into(), Value::Number(found[1].len() as f64)),
                ("text".into(), Value::String(title.to_owned())),
                ("slug".into(), Value::String(slugify(title))),
            ])
        })
        .collect()
}

fn slugify(text: &str) -> String {
    static STEPS: LazyLock<[(Regex, &str); 4]> = LazyLock::new(|| {
        [
            (regex(r"[^0-9A-Za-z_\s-]"), ""),
            (regex(r"\s+"), "-"),
            (regex(r"--+"), "-"),
            (Regex::new(r"^-|-$").expect("the regex is valid"), ""),
        ]
    });
    STEPS
        .iter()
        .fold(text.to_lowercase(), |text, (pattern, with)| {
            pattern.replace_all(&text, *with).into_owned()
        })
}

/// Compiles a regex where `^`, `$` and `.` treat `\r` as a line ending, as
/// they do in JavaScript.
fn regex(pattern: &str) -> Regex {
    Regex::new(&format!("(?mR){pattern}")).expect("the regex is valid")
}

fn to_html(markdown: &str) -> String {
    static CODE_BLOCK: LazyLock<Regex> =
        LazyLock::new(|| regex(r"```[0-9A-Za-z_]*\n((?s:.*?))```"));
    // The order matters, as later steps see the output of earlier ones
    static BEFORE_CODE: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r"^######\s+(.+)$", "<h6>$1</h6>"),
            (r"^#####\s+(.+)$", "<h5>$1</h5>"),
            (r"^####\s+(.+)$", "<h4>$1</h4>"),
            (r"^###\s+(.+)$", "<h3>$1</h3>"),
            (r"^##\s+(.+)$", "<h2>$1</h2>"),
            (r"^#\s+(.+)$", "<h1>$1</h1>"),
        ]
        .map(|(pattern, with)| (regex(pattern), with))
        .into()
    });
    static AFTER_CODE: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
        [
            (r"`([^`]+)`", "<code>$1</code>"),
            (r"\*\*([^*]+)\*\*", "<strong>$1</strong>"),
            (r"__([^_]+)__", "<strong>$1</strong>"),
            (r"\*([^*]+)\*", "<em>$1</em>"),
            (r"_([^_]+)_", "<em>$1</em>"),
            (r"!\[([^\]]*)\]\(([^)]+)\)", r#"<img src="$2" alt="$1">"#),
            (r"\[([^\]]+)\]\(([^)]+)\)", r#"<a href="$2">$1</a>"#),
            (r"^---+$", "<hr>"),
            (r"^\*\*\*+$", "<hr>"),
            (r"^[-*+]\s+(.+)$", "<li>$1</li>"),
            (r"^[0-9]+\.\s+(.+)$", "<li>$1</li>"),
            (r"((?:<li>.*</li>\n?)+)", "<ul>\n$1</ul>\n"),
            (r"^&gt;\s+(.+)$", "<blockquote>$1</blockquote>"),
        ]
        .map(|(pattern, with)| (regex(pattern), with))
        .into()
    });
    static PARAGRAPH_BREAK: LazyLock<Regex> = LazyLock::new(|| regex(r"\n\n+"));
    static BLOCK_ELEMENT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^<(h[1-6]|ul|ol|li|pre|blockquote|hr|p)").expect("the regex is valid")
    });

    let apply = |html: String, steps: &[(Regex, &str)]| {
        steps.iter().fold(html, |html, (pattern, with)| {
            pattern.replace_all(&html, *with).into_owned()
        })
    };
    let escaped = markdown
        .replace("\r\n", "\n")
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let html = apply(escaped, &BEFORE_CODE);
    let html = CODE_BLOCK
        .replace_all(&html, |found: &Captures| {
            format!("<pre><code>{}</code></pre>", js_trim(&found[1]))
        })
        .into_owned();
    let html = apply(html, &AFTER_CODE);

    PARAGRAPH_BREAK
        .split(&html)
        .map(js_trim)
        .filter(|block| !block.is_empty())
        .map(|block| match BLOCK_ELEMENT.is_match(block) {
            true => block.to_owned(),
            false => format!("<p>{}</p>", block.replace('\n', "<br>")),
        })
        .collect::<Vec<_>>()
        .join("\n")
}
