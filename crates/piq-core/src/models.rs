//! Checks every reachable state for a small set of paths and documents.

use crate::document::frontmatter::{find_fence, Fence};
use crate::path_pattern::PathPattern;
use kla::{Disabled, Explore, Machine};
use std::ops::Range;

/// A scan can require a param the path has, then narrow it to its exact value.
/// Neither step should prevent the directory listing from reaching the file.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Scan<'a> {
    pattern: &'a str,
    path: &'a str,
    params: Vec<Option<&'a str>>,
    required: Vec<bool>,
    exact: Vec<Option<String>>,
}

impl Machine for Scan<'_> {
    type Event = usize;
    type Output = ();

    fn step(&mut self, i: usize, _: &mut Vec<()>) -> Result<(), Disabled> {
        let value = self.params[i].ok_or(Disabled)?;
        if self.exact[i].is_some() {
            return Err(Disabled);
        }
        if self.required[i] {
            self.exact[i] = Some(value.to_owned());
        }
        self.required[i] = true;
        Ok(())
    }

    fn invariant(&self) -> Result<(), &'static str> {
        let pattern = PathPattern::parse(self.pattern).unwrap();
        let names: Vec<_> = self.path.split('/').collect();
        for variant in pattern.variants(&self.exact, &self.required) {
            if variant.len() == names.len()
                && variant
                    .iter()
                    .zip(&names)
                    .all(|(part, name)| part.may_match(name))
            {
                return Ok(());
            }
        }
        Err("scan skipped a matching path")
    }
}

impl Explore for Scan<'_> {
    fn events(&self, out: &mut Vec<usize>) {
        out.extend(0..self.params.len());
    }

    fn quiet(&self) -> Result<(), &'static str> {
        Ok(())
    }
}

#[test]
fn matching_scans_preserve_files_with_optional_segments() {
    for (pattern, path) in [
        ("{a:.+}</{b}>/{slug}.md", "x/y/z.md"),
        ("{a:^([a-z/]+)}</{b}>/{slug}.md", "a/b/post.md"),
        ("{a:(?-u:[a-z/]+)}</{b}>/{slug}.md", "a/b/post.md"),
        ("{a:[a-z/]+}</{b}></{x}/{y}>/{slug}.md", "p/q/1/s.md"),
        (
            "<archive/>posts/{section:.+}/{slug}.md",
            "posts/a/b/story.md",
        ),
        ("{section:.+}</{x}/{y}>/{slug}.md", "a/b/name.md"),
        (
            "<v{a:[0-9]*}/><{b}/>v{c:[0-9]*}/{d:.+}/{slug}.md",
            "v/a/b/post.md",
        ),
        ("{a}/<{n:[0-9]*}>.md", "x/.md"),
        ("{a}/<{b}><.md>", "x/.md"),
        ("<{a}/>{b}</.md>", "x/.md"),
        ("{year}/<{month}/>{slug}.md", "2024/01/post.md"),
        ("{year}/<{month}/>{slug}.md", "2024/post.md"),
        (
            "{root:.+}/.cache/{branch:.+}</{x}/{y}>/{slug}.md",
            "a/b/.cache/c/d/one.md",
        ),
    ] {
        let captures = PathPattern::parse(pattern).unwrap().captures(path).unwrap();
        let n = captures.iter().flatten().count();
        let model = Scan {
            pattern,
            path,
            required: vec![false; captures.len()],
            exact: vec![None; captures.len()],
            params: captures
                .into_iter()
                .map(|span| span.map(|(start, end)| &path[start as usize..end as usize]))
                .collect(),
        };
        let stats = kla::checker(model).exact().check().unwrap();
        assert_eq!(stats.distinct, 3usize.pow(n as u32), "{pattern} {path}");
    }
}

/// Only the last two byte counts can affect the next search for the fence.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
struct Reads<'a> {
    text: &'a str,
    yaml: Range<usize>,
    body: usize,
    complete: usize,
    previous: usize,
    end: usize,
}

impl Machine for Reads<'_> {
    type Event = usize;
    type Output = ();

    fn step(&mut self, next: usize, _: &mut Vec<()>) -> Result<(), Disabled> {
        self.previous = self.end;
        self.end = next;
        Ok(())
    }

    fn invariant(&self) -> Result<(), &'static str> {
        let bytes = self.text.as_bytes();
        let found = find_fence(&bytes[..self.end], self.previous, self.end == bytes.len());
        let expected = if self.end < self.complete {
            Fence::Open
        } else {
            Fence::Closed {
                start: self.yaml.start,
                end: self.yaml.end,
                body: self.body,
            }
        };
        if found == expected {
            Ok(())
        } else {
            Err("short reads changed the closing fence")
        }
    }
}

impl Explore for Reads<'_> {
    fn events(&self, out: &mut Vec<usize>) {
        if self.end < self.complete {
            out.extend(self.end + 1..=self.text.len());
        }
    }

    fn quiet(&self) -> Result<(), &'static str> {
        Ok(())
    }
}

#[test]
fn every_sequence_of_short_reads_finds_the_same_closing_fence() {
    for (head, yaml, newline, spaces, body) in [
        ("---\n", "a: 💡\n---draft: yes", "\n", " \t ", "body"),
        ("\u{feff}--- \t\r\n", "é: 1", "\r\n", "\t", "body"),
        ("---\n", "a: ---", "\n", " ", ""),
    ] {
        let block = format!("{head}{yaml}{newline}---{spaces}");
        let ending = if body.is_empty() { "" } else { newline };
        let text = format!("{block}{ending}{body}");
        let n = block.len() + ending.len();
        let model = Reads {
            text: &text,
            yaml: head.len()..head.len() + yaml.len(),
            body: block.len(),
            complete: n,
            previous: 0,
            end: 0,
        };
        let stats = kla::checker(model).exact().check().unwrap();
        // The initial state, every pair up to the fence, and reads into the body.
        assert_eq!(
            stats.distinct,
            1 + n * (n + 1) / 2 + n * body.len(),
            "{text:?}"
        );
    }
}
