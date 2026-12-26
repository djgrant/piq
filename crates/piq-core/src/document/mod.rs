//! The markdown document format: frontmatter between `---` fences, then a body.

pub(crate) mod frontmatter;
pub(crate) mod markdown;
mod yaml;

use crate::{BodyPart, Error, Value};
use frontmatter::{find_fence, AllKeys, Fence};

/// Returns a document's frontmatter fields as an object, or `None` when the
/// document has no frontmatter.
pub fn parse_frontmatter(text: &str) -> Result<Option<Value>, Error> {
    match find_fence(text.as_bytes(), 0, true) {
        Fence::Closed { start, end, .. } => {
            let mut fields = AllKeys::default();
            frontmatter::parse(&text[start..end], &mut fields);
            Ok(Some(Value::Object(fields.0)))
        }
        Fence::Missing => Ok(None),
        Fence::Open => Err(Error::new(frontmatter::NOT_CLOSED)),
        Fence::Malformed => Err(Error::new(frontmatter::MALFORMED)),
    }
}

/// Returns parts of a document's body as an object. The text may start with
/// frontmatter.
pub fn parse_body(text: &str, parts: &[BodyPart]) -> Value {
    let body = markdown::body_text(text.as_bytes());
    let part = |part: &BodyPart| (part.name().to_owned(), markdown::body_part(*part, &body));
    Value::Object(parts.iter().map(part).collect())
}
