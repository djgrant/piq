//! Path patterns such as `{year}/{date}< {time}> - {slug}.md`.

use crate::unicode::compose;
use crate::Error;
use memchr::memmem;
use regex::Regex;
use regex_syntax::hir::{Class, Hir, HirKind};

#[derive(Debug, Clone)]
enum Part {
    Literal(String),
    Param {
        index: usize,
        constraint: Option<String>,
    },
}

#[derive(Debug, Clone)]
struct Chunk {
    optional: bool,
    parts: Vec<Part>,
}

/// The byte range of each param in a path. `None` for params in an optional
/// segment that the path does not have.
pub type Captures = Vec<Option<(u32, u32)>>;

/// One path segment of a pattern, used to test a single directory entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment(Vec<Token>);

#[derive(Debug, Clone, PartialEq)]
enum Token {
    /// Text from the pattern
    Literal(String),
    /// The only value that a scan accepts for a param
    Exact(String),
    Any,
    /// A regex that can also match the slash of an omitted directory
    Across,
}

#[derive(Clone)]
pub struct PathPattern {
    chunks: Vec<Chunk>,
    pub params: Vec<String>,
    /// Set when a param has its own regex, which the direct matcher cannot run
    regex: Option<Regex>,
}

impl PathPattern {
    pub fn parse(pattern: &str) -> Result<Self, Error> {
        let pattern = &*compose(pattern);
        let mut params = vec![];
        let mut chunks = vec![];
        let mut rest = pattern;
        while !rest.is_empty() {
            let open = rest.find('<').unwrap_or(rest.len());
            if open > 0 {
                chunks.push(Chunk {
                    optional: false,
                    parts: parse_parts(&rest[..open], &mut params),
                });
            }
            if open == rest.len() {
                break;
            }
            let close = rest[open..].find('>').ok_or_else(|| {
                Error::new(format!("Unclosed optional segment in pattern: {pattern}"))
            })? + open;
            let inner = &rest[open + 1..close];
            if inner.contains('<') {
                return Err(Error::new(format!(
                    "Nested optional segments are not supported: {pattern}"
                )));
            }
            chunks.push(Chunk {
                optional: true,
                parts: parse_parts(inner, &mut params),
            });
            rest = &rest[close + 1..];
        }
        let constrained = chunks.iter().flat_map(|c| &c.parts).any(|p| {
            matches!(
                p,
                Part::Param {
                    constraint: Some(_),
                    ..
                }
            )
        });
        let regex = constrained
            .then(|| Regex::new(&to_regex(&chunks)).map_err(|e| Error::new(e.to_string())))
            .transpose()?;
        Ok(Self {
            chunks,
            params,
            regex,
        })
    }

    /// Matches a composed path relative to the base, returning the span of each param.
    pub fn captures(&self, path: &str) -> Option<Captures> {
        if let Some(regex) = &self.regex {
            let found = regex.captures(path)?;
            return Some(
                (0..self.params.len())
                    .map(|i| {
                        found
                            .name(&group_name(i))
                            .map(|m| (m.start() as u32, m.end() as u32))
                    })
                    .collect(),
            );
        }
        let mut captures = vec![None; self.params.len()];
        self.match_chunk(0, path, 0, &mut captures)
            .then_some(captures)
    }

    fn match_chunk(&self, chunk: usize, path: &str, at: usize, captures: &mut Captures) -> bool {
        let Some(c) = self.chunks.get(chunk) else {
            return at == path.len();
        };
        if self.match_parts(chunk, 0, path, at, captures) {
            return true;
        }
        if !c.optional {
            return false;
        }
        for part in &c.parts {
            if let Part::Param { index, .. } = part {
                captures[*index] = None;
            }
        }
        self.match_chunk(chunk + 1, path, at, captures)
    }

    /// Params take the shortest text that lets the rest of the pattern match,
    /// like the non-greedy groups in the equivalent regex.
    fn match_parts(
        &self,
        chunk: usize,
        part: usize,
        path: &str,
        at: usize,
        captures: &mut Captures,
    ) -> bool {
        let parts = &self.chunks[chunk].parts;
        match parts.get(part) {
            None => self.match_chunk(chunk + 1, path, at, captures),
            Some(Part::Literal(s)) => {
                path.as_bytes()[at..].starts_with(s.as_bytes())
                    && self.match_parts(chunk, part + 1, path, at + s.len(), captures)
            }
            Some(Part::Param { index, .. }) => {
                let segment = &path[at..];
                let limit = segment.find('/').unwrap_or(segment.len());
                let mut try_end = |len: usize| {
                    captures[*index] = Some((at as u32, (at + len) as u32));
                    self.match_parts(chunk, part + 1, path, at + len, captures)
                };
                if let Some(Part::Literal(next)) = parts.get(part + 1) {
                    // Only positions where the next literal occurs can match
                    for len in memmem::find_iter(segment.as_bytes(), next.as_bytes()) {
                        if len > limit {
                            return false;
                        }
                        if len > 0 && try_end(len) {
                            return true;
                        }
                    }
                    return false;
                }
                segment[..limit]
                    .char_indices()
                    .map(|(i, c)| i + c.len_utf8())
                    .any(try_end)
            }
        }
    }

    /// Returns the path segments of every way to include or omit the optional
    /// segments. `exact` gives params whose value is already known, and
    /// `required` marks params the path must have.
    pub fn variants(&self, exact: &[Option<String>], required: &[bool]) -> Vec<Vec<Segment>> {
        // A regex can take the place of an optional directory. A hidden file
        // can also be listed by the variant that spells out its dot, but match
        // another variant. In both cases the scan can only rule out depths.
        let by_name = !required.contains(&true)
            || !self.chunks.iter().any(|c| c.optional)
            || (self.names_decide_params() && !self.can_list_hidden());
        let optional_slash = self.has_optional_slash();
        let mut min_segments = 1;
        let mut variants: Vec<Vec<Token>> = vec![vec![]];
        for chunk in &self.chunks {
            let needed = !chunk.optional
                || chunk
                    .parts
                    .iter()
                    .any(|p| matches!(p, Part::Param { index, .. } if required[*index]));
            let tokens: Vec<Token> = chunk
                .parts
                .iter()
                .map(|p| match p {
                    Part::Literal(s) => {
                        if !by_name && needed {
                            min_segments += s.matches('/').count();
                        }
                        Token::Literal(s.clone())
                    }
                    Part::Param { index, constraint } => {
                        if let Some(value) = exact[*index].as_ref().filter(|_| by_name) {
                            Token::Exact(value.clone())
                        } else if optional_slash
                            && constraint.as_deref().is_some_and(may_match_slash)
                        {
                            Token::Across
                        } else {
                            Token::Any
                        }
                    }
                })
                .collect();
            let omittable = chunk.optional && (!by_name || !needed);
            let omitted = if omittable { variants.clone() } else { vec![] };
            for variant in &mut variants {
                variant.extend(tokens.iter().cloned());
            }
            variants.extend(omitted);
        }
        let mut result: Vec<Vec<Segment>> = vec![];
        for variant in variants {
            let segments = split_segments(variant);
            if segments.len() >= min_segments && !result.contains(&segments) {
                result.push(segments);
            }
        }
        if optional_slash {
            expand_spans(&mut result);
        }
        result
    }

    fn can_list_hidden(&self) -> bool {
        let mut at_start = true;
        for chunk in &self.chunks {
            let skipped = chunk.optional && at_start;
            for part in &chunk.parts {
                if let Part::Literal(s) = part {
                    if (at_start && s.starts_with('.')) || s.contains("/.") {
                        return true;
                    }
                    at_start = s.ends_with('/');
                } else {
                    at_start = false;
                }
            }
            at_start |= skipped;
        }
        false
    }

    /// Returns patterns that match the paths of directories, which end in `/`.
    /// The index is how many segments the path has. In such a path, a param has
    /// the same index and value as in every path below the directory that this
    /// pattern matches.
    ///
    /// There is only a pattern for directories whose name has a param in
    /// `tested`, and only up to the first optional segment, because the params
    /// after it depend on whether a path has that segment.
    pub fn directories(&self, tested: &[bool]) -> Vec<Option<PathPattern>> {
        let mut directories = vec![None];
        let parts = match self.chunks.first() {
            Some(chunk) if !chunk.optional => &chunk.parts,
            _ => return directories,
        };
        if !self.names_decide_params() {
            return directories;
        }
        let mut is_tested = false;
        for (i, part) in parts.iter().enumerate() {
            match part {
                Part::Param { index, .. } => is_tested |= tested[*index],
                Part::Literal(text) => {
                    for (slash, _) in text.match_indices('/') {
                        let end = Part::Literal(text[..=slash].to_owned());
                        directories.push(match is_tested {
                            true => self.with_parts([&parts[..i], &[end]].concat()),
                            false => None,
                        });
                        is_tested = false;
                    }
                }
            }
        }
        directories
    }

    fn has_optional_slash(&self) -> bool {
        self.chunks.iter().filter(|c| c.optional).any(|c| {
            let mut parts = c.parts.iter();
            parts.any(|p| matches!(p, Part::Literal(s) if s.contains('/')))
        })
    }

    /// Reports whether the name of a directory before the first optional segment
    /// always decides the params in it. A param's own regex can prevent this.
    fn names_decide_params(&self) -> bool {
        let regexes = || {
            let parts = self.chunks.iter().flat_map(|c| &c.parts);
            parts.filter_map(|part| match part {
                Part::Param { constraint, .. } => constraint.as_deref(),
                Part::Literal(_) => None,
            })
        };
        // Paths are only listed as deep as the pattern goes. A param can then
        // only match a `/` in place of one in an optional segment
        let optional_slash = self.has_optional_slash();
        regexes().all(|regex| {
            // A regex such as `x)|(y` is only valid inside the group of its
            // param, and changes the meaning of the pattern around it. One such
            // as `(?x)#` is only valid outside the group
            let grouped = regex_syntax::parse(&format!("({regex})"));
            match (regex_syntax::parse(regex), grouped) {
                (Ok(hir), Ok(_)) => !(optional_slash && has_slash(&hir)),
                _ => false,
            }
        })
    }

    /// Returns this pattern with other parts, which use the same param indexes.
    fn with_parts(&self, parts: Vec<Part>) -> Option<Self> {
        let chunks = vec![Chunk {
            optional: false,
            parts,
        }];
        // The regex and the direct matcher can split a name in different ways,
        // so this has to use the one that matches whole paths
        let regex = match self.regex {
            Some(_) => Some(Regex::new(&to_regex(&chunks)).ok()?),
            None => None,
        };
        Some(Self {
            chunks,
            params: self.params.clone(),
            regex,
        })
    }
}

fn may_match_slash(regex: &str) -> bool {
    regex_syntax::parse(regex).map_or(true, |hir| has_slash(&hir))
}

/// Reports whether a regex has `/` in any of its text or classes, and so may
/// match text that contains it.
fn has_slash(hir: &Hir) -> bool {
    match hir.kind() {
        HirKind::Empty | HirKind::Look(_) => false,
        HirKind::Literal(literal) => literal.0.contains(&b'/'),
        HirKind::Class(Class::Unicode(class)) => {
            let mut ranges = class.ranges().iter();
            ranges.any(|r| (r.start()..=r.end()).contains(&'/'))
        }
        HirKind::Class(Class::Bytes(class)) => {
            let mut ranges = class.ranges().iter();
            ranges.any(|r| (r.start()..=r.end()).contains(&b'/'))
        }
        HirKind::Repetition(repetition) => has_slash(&repetition.sub),
        HirKind::Capture(capture) => has_slash(&capture.sub),
        HirKind::Concat(hirs) | HirKind::Alternation(hirs) => hirs.iter().any(has_slash),
    }
}

fn parse_parts(text: &str, params: &mut Vec<String>) -> Vec<Part> {
    let mut parts = vec![];
    let mut literal_start = 0;
    let mut at = 0;
    while let Some(open) = text[at..].find('{').map(|i| at + i) {
        // Other uses of braces are literal text
        let Some((name, constraint, end)) = parse_placeholder(&text[open..]) else {
            at = open + 1;
            continue;
        };
        if open > literal_start {
            parts.push(Part::Literal(text[literal_start..open].to_owned()));
        }
        parts.push(Part::Param {
            index: params.len(),
            constraint: constraint.map(|c| c.trim().to_owned()),
        });
        params.push(name.to_owned());
        at = open + end;
        literal_start = at;
    }
    if literal_start < text.len() {
        parts.push(Part::Literal(text[literal_start..].to_owned()));
    }
    parts
}

/// Parses `{name}` or `{name:constraint}` at the start of the text, and returns
/// where it ends.
fn parse_placeholder(text: &str) -> Option<(&str, Option<&str>, usize)> {
    let close = text.find('}')?;
    let inner = &text[1..close];
    let (name, constraint) = match inner.split_once(':') {
        Some((name, constraint)) => (name, Some(constraint)),
        None => (inner, None),
    };
    let valid_name = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    let valid = valid_name && constraint.is_none_or(|c| !c.is_empty() && !c.contains('{'));
    valid.then_some((name, constraint, close + 1))
}

/// Names a param's group. Groups inside a param's own regex would shift
/// numbers, and param names can repeat.
fn group_name(param: usize) -> String {
    format!("__param{param}")
}

fn to_regex(chunks: &[Chunk]) -> String {
    let mut out = String::from("^");
    for chunk in chunks {
        if chunk.optional {
            out.push_str("(?:");
        }
        for part in &chunk.parts {
            match part {
                Part::Literal(s) => out.push_str(&regex::escape(s)),
                Part::Param { index, constraint } => {
                    out.push_str(&format!("(?<{}>", group_name(*index)));
                    out.push_str(constraint.as_deref().unwrap_or("[^/]+?"));
                    out.push(')');
                }
            }
        }
        if chunk.optional {
            out.push_str(")?");
        }
    }
    out.push('$');
    out
}

fn split_segments(tokens: Vec<Token>) -> Vec<Segment> {
    let mut segments = vec![Segment(vec![])];
    let push = |segments: &mut Vec<Segment>, token: Token| {
        let tokens = &mut segments.last_mut().expect("never empty").0;
        match (tokens.last_mut(), token) {
            (Some(Token::Literal(a)), Token::Literal(b)) => a.push_str(&b),
            (_, token) => tokens.push(token),
        }
    };
    for token in tokens {
        match token {
            token @ (Token::Any | Token::Across | Token::Exact(_)) => push(&mut segments, token),
            Token::Literal(s) => {
                for (i, piece) in s.split('/').enumerate() {
                    if i > 0 {
                        segments.push(Segment(vec![]));
                    }
                    if !piece.is_empty() {
                        push(&mut segments, Token::Literal(piece.to_owned()));
                    }
                }
            }
        }
    }
    segments
}

/// A regex can use any number of the slashes left by omitted directories.
/// Split at that param so literals on either side still constrain the names.
fn expand_spans(variants: &mut Vec<Vec<Segment>>) {
    let depth = variants.iter().map(Vec::len).max().unwrap_or(0);
    let mut i = 0;
    while i < variants.len() {
        if variants[i].len() < depth {
            for j in 0..variants[i].len() {
                let Some(at) = variants[i][j].0.iter().position(|t| *t == Token::Across) else {
                    continue;
                };
                let mut longer = variants[i].clone();
                let rest = longer[j].0.split_off(at);
                longer[j].0.push(Token::Any);
                longer.insert(j + 1, Segment(rest));
                if !variants.contains(&longer) {
                    variants.push(longer);
                }
            }
        }
        i += 1;
    }
}

impl Segment {
    /// Reports whether one param makes up the whole segment.
    pub fn is_any(&self) -> bool {
        self.0 == [Token::Any]
    }

    /// Returns the name when the pattern has no params here. Leaves out names
    /// with accents, as the file can have another form of them.
    pub fn literal(&self) -> Option<&str> {
        match self.0.as_slice() {
            [Token::Literal(s)] if s.is_ascii() => Some(s),
            _ => None,
        }
    }

    /// Returns the name when only one name can match.
    pub fn known(&self) -> Option<&str> {
        match self.0.as_slice() {
            [Token::Literal(s) | Token::Exact(s)] => Some(s),
            _ => None,
        }
    }

    /// Tests a directory entry's composed name. This can accept names the full pattern
    /// rejects, so matching paths still need [`PathPattern::captures`].
    pub fn may_match(&self, name: &str) -> bool {
        let first = self.0.first();
        // Hidden entries only match when the pattern itself starts with the
        // dot. A scan for a hidden name must not add rows
        if name.starts_with('.') && !matches!(first, Some(Token::Literal(_))) {
            return false;
        }
        if let Some(known) = self.known() {
            return name == known;
        }
        if let Some(Token::Literal(s) | Token::Exact(s)) = first {
            if !name.starts_with(s.as_str()) {
                return false;
            }
        }
        match self.0.last() {
            Some(Token::Literal(s) | Token::Exact(s)) => name.ends_with(s.as_str()),
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PathPattern;

    #[test]
    fn an_optional_extension_still_lets_a_scan_rule_out_directories() {
        let pattern = PathPattern::parse("{year}/<{month}/>{slug}<.md>").unwrap();
        let exact = [None, Some("02".to_owned()), None];
        let variants = pattern.variants(&exact, &[false, true, false]);
        assert!(!variants.is_empty());
        for variant in variants {
            assert!(variant[1].may_match("02"));
            assert!(!variant[1].may_match("01"));
        }
    }

    /// Returns the params that the path of a directory gives, or `None` when
    /// the pattern does not say what they are.
    fn params(pattern: &str, dir: &str) -> Option<Vec<String>> {
        let pattern = PathPattern::parse(pattern).unwrap();
        let mut directories = pattern.directories(&vec![true; pattern.params.len()]);
        let depth = dir.matches('/').count();
        let directory = directories.drain(..).nth(depth)??;
        let captures = directory.captures(dir)?;
        let found = captures.into_iter().flatten();
        Some(
            found
                .map(|(start, end)| dir[start as usize..end as usize].to_owned())
                .collect(),
        )
    }

    #[test]
    fn directories_give_the_params_that_paths_do() {
        for (pattern, dir) in [
            ("box-{box}/{slug}.md", "box-INBOX/"),
            ("{a}-{b}/{slug}.md", "x-y-z/"),
            ("{a}/v{b}/{slug}.md", "x/v1/"),
            // The direct matcher and a regex split these names differently
            ("{a}--{b}/{slug}.md", "----b/"),
            ("{a}--{b}/{slug:[a-z]+}.md", "----b/"),
            ("{a:-+}{b}/{slug}.md", "--b/"),
            ("v{n:[0-9]*}/{slug}.md", "v/"),
            ("{a:x$|x}{b}/{slug}.md", "xy/"),
            ("{year}/<{month}/>{slug}.md", "2024/"),
        ] {
            let path = format!("{dir}slug.md");
            let captures = PathPattern::parse(pattern).unwrap().captures(&path);
            let captures = captures.unwrap().into_iter().flatten();
            let mut expected: Vec<&str> = captures
                .map(|(start, end)| &path[start as usize..end as usize])
                .collect();
            assert_eq!(expected.pop(), Some("slug"));
            assert_eq!(params(pattern, dir).unwrap(), expected, "{pattern}");
        }
    }

    #[test]
    fn some_directories_do_not_give_params() {
        for (pattern, dir) in [
            // An optional segment comes before the directory or is part of it
            ("<{a}/>{b}/{slug}.md", "x/"),
            ("{a}< {b}>/{slug}.md", "x/"),
            ("{a}/<{b}/>{slug}.md", "x/y/"),
            // The param can take the place of an optional directory
            ("{a:.+}/<{b}/>{slug}.md", "x/"),
            ("{a}/{b:x|y/z}</{c}>/{slug}.md", "x/"),
            // The regex changes the pattern around it
            ("{a:x)|(y}/{slug}.md", "x/"),
            ("{a:(?x)#}/{b:x\n.+?}/{slug:.+}.md", "x/y/"),
        ] {
            assert_eq!(params(pattern, dir), None, "{pattern}");
        }
        assert!(params("{a:[^/]+}/<{b}/>{slug}.md", "x/").is_some());
        // Every `/` in a path is one of the pattern's
        assert!(params("{a:.+}/{slug}<.md>", "x/").is_some());
    }

    #[test]
    fn only_directories_with_tested_params_have_a_pattern() {
        let pattern = PathPattern::parse("posts/{year}/{month}/{slug}.md").unwrap();
        let directories = pattern.directories(&[false, true, true]);
        let has_pattern: Vec<bool> = directories.iter().map(Option::is_some).collect();
        assert_eq!(has_pattern, [false, false, false, true]);
    }
}
