//! Directory listing, limited to entries the pattern can match.

use super::parallel::parallel_map;
use crate::path_pattern::{Segment, Values};
use crate::plan::Condition;
use crate::unicode::compose;
use crate::Error;
use std::borrow::Cow;
use std::fs::DirEntry;
use std::io;
use std::path::Path;

pub struct Dir {
    /// Path relative to the base, empty or ending in `/`
    path: String,
    /// Indexes of the pattern variants that match every segment so far
    variants: Vec<usize>,
}

impl Dir {
    /// Returns a directory whose path can match any of the variants.
    pub fn new(path: String, variants: &Variants) -> Self {
        Self {
            path,
            variants: (0..variants.segments.len()).collect(),
        }
    }
}

/// The path segments of each way that the pattern can match, and the scan that
/// rules out directories.
pub struct Variants {
    pub segments: Vec<Vec<Segment>>,
    scan: Vec<Condition>,
    /// Whether each variant has each param
    present: Vec<Vec<bool>>,
    /// For each variant, whether the name of a directory at each depth tells
    /// the value of a param that the scan tests
    checks: Vec<Vec<bool>>,
}

impl Variants {
    /// Leaves out the variants that the scan rules out, such as those without
    /// a param that it needs.
    pub fn new(segments: Vec<Vec<Segment>>, scan: &[Condition], params: usize) -> Self {
        let mut tested = vec![false; params];
        for condition in scan {
            mark_tested(condition, &mut tested);
        }
        let present = |segments: &[Segment]| {
            let mut present = vec![false; params];
            for index in segments.iter().flat_map(Segment::params) {
                present[index] = true;
            }
            present
        };
        let mut variants = Self {
            present: segments.iter().map(|s| present(s)).collect(),
            segments,
            scan: scan.to_vec(),
            checks: vec![],
        };
        let allowed: Vec<bool> = (0..variants.segments.len())
            .map(|v| variants.allows(v, &[]))
            .collect();
        variants.segments = keep(variants.segments, &allowed);
        variants.present = keep(variants.present, &allowed);
        variants.checks = variants
            .segments
            .iter()
            .map(|segments| {
                // Only directories are checked, as each file is tested anyway
                let directories = &segments[..segments.len() - 1];
                directories
                    .iter()
                    .map(|segment| segment.params().any(|index| tested[index]))
                    .collect()
            })
            .collect();
        variants
    }

    /// Reports whether a directory at this depth can tell the scan something
    /// new about a file below it, for some variant.
    pub fn checks(&self, depth: usize) -> bool {
        self.checks
            .iter()
            .any(|checks| checks.get(depth) == Some(&true))
    }

    /// Reports whether the scan can accept a file below the directories with
    /// these composed names, through a variant whose segments they match.
    fn allows(&self, variant: usize, names: &[&str]) -> bool {
        // `Some(None)` is a param that the variant does not have, and `None`
        // one whose value is not known yet
        let mut known: Vec<Option<Option<&str>>> = self.present[variant]
            .iter()
            .map(|&present| (!present).then_some(None))
            .collect();
        for (segment, name) in self.segments[variant].iter().zip(names) {
            match segment.values(name) {
                Values::Known(values) => {
                    for (index, value) in values {
                        known[index] = Some(Some(value));
                    }
                }
                Values::Unknown => {}
                Values::NoMatch => return false,
            }
        }
        let test = |index: usize, constraint: &crate::Constraint| {
            known[index].map(|value| constraint.matches_param(value))
        };
        self.scan
            .iter()
            .all(|condition| condition.decide(&test) != Some(false))
    }

    /// Returns the variants through which the scan can accept a file below the
    /// directory `name` in `parent`, which is `depth` segments down.
    pub fn allowed(
        &self,
        mut variants: Vec<usize>,
        parent: &[Cow<str>],
        name: &str,
        depth: usize,
    ) -> Vec<usize> {
        if self.checks(depth) {
            let mut names: Vec<&str> = parent.iter().map(|name| &**name).collect();
            names.push(name);
            variants.retain(|&v| !self.checks[v][depth] || self.allows(v, &names));
        }
        variants
    }
}

/// Returns the items whose flag is set.
fn keep<T>(items: Vec<T>, flags: &[bool]) -> Vec<T> {
    let kept = items.into_iter().zip(flags).filter(|(_, keep)| **keep);
    kept.map(|(item, _)| item).collect()
}

fn mark_tested(condition: &Condition, tested: &mut [bool]) {
    match condition {
        Condition::Test(index, _) => tested[*index] = true,
        Condition::Any(items) | Condition::All(items) => {
            items.iter().for_each(|item| mark_tested(item, tested))
        }
    }
}

/// Returns the composed names of the directories in a path that ends in `/`.
pub fn composed_names(path: &str) -> Vec<Cow<'_, str>> {
    path.split_terminator('/').map(compose).collect()
}

/// Files found by [`list_files`].
pub struct Listed {
    /// Paths relative to the base, in no particular order
    pub files: Vec<String>,
    /// How many directories were listed
    pub dirs: usize,
}

/// Lists files that may match any of the variants, below directories that are
/// each `depth` segments down from `base`.
pub fn list_files(
    base: &Path,
    mut level: Vec<Dir>,
    mut depth: usize,
    variants: &Variants,
    threads: usize,
) -> Result<Listed, Error> {
    let mut found = Listed {
        files: vec![],
        dirs: 0,
    };
    while !level.is_empty() {
        let listed = parallel_map(
            &level,
            threads,
            1,
            || (),
            |(), dir| {
                list_dir(base, dir, variants, depth)
                    .map_err(|e| list_error(&base.join(&dir.path), e))
            },
        );
        level = vec![];
        for result in listed {
            let (files, dirs, was_listed) = result?;
            found.files.extend(files);
            found.dirs += usize::from(was_listed);
            level.extend(dirs);
        }
        depth += 1;
    }
    Ok(found)
}

pub fn list_error(dir: &Path, error: io::Error) -> Error {
    Error::new(format!("Cannot list {}: {error}", dir.display()))
}

/// Reports whether a path no longer exists, or never did.
pub fn is_gone(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

#[derive(PartialEq)]
enum Kind {
    File,
    Dir,
}

/// Follows symbolic links. Returns `None` for broken links, entries that were
/// deleted and special files.
fn kind(entry: &DirEntry) -> io::Result<Option<Kind>> {
    let kind = entry.file_type().and_then(|kind| {
        if kind.is_symlink() {
            return Ok(std::fs::metadata(entry.path())?.file_type());
        }
        Ok(kind)
    });
    Ok(match kind {
        Ok(kind) if kind.is_file() => Some(Kind::File),
        Ok(kind) if kind.is_dir() => Some(Kind::Dir),
        Ok(_) => None,
        Err(e) if is_gone(&e) => None,
        // Opening the entry reports the problem, if the query needs it
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Some(Kind::File),
        // A link to itself
        Err(_) if entry.file_type().is_ok_and(|kind| kind.is_symlink()) => None,
        Err(e) => return Err(e),
    })
}

/// Returns the names of the directories in `dir` that a param may match.
pub fn list_dir_names(dir: &Path) -> io::Result<Vec<String>> {
    let mut names = vec![];
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if kind(&entry)? == Some(Kind::Dir) {
            let name = entry.file_name().into_string();
            names.extend(name.ok().filter(|name| !name.starts_with('.')));
        }
    }
    Ok(names)
}

/// Returns the files and the directories that may match, and whether `dir`
/// itself was listed.
fn list_dir(
    base: &Path,
    dir: &Dir,
    all: &Variants,
    depth: usize,
) -> io::Result<(Vec<String>, Vec<Dir>, bool)> {
    let variants = &all.segments;
    let mut files = vec![];
    let mut dirs: Vec<Dir> = vec![];
    let is_last = |v: usize| variants[v].len() == depth + 1;

    // Directories that the pattern names are entered without listing their
    // parent. Names from a scan are looked up, as macOS and Windows would also
    // open a directory whose name differs in case
    let mut listed = vec![];
    for &v in &dir.variants {
        match variants[v][depth].literal() {
            Some(name) if !is_last(v) => {
                let path = format!("{}{name}/", dir.path);
                match dirs.iter_mut().find(|d| d.path == path) {
                    Some(existing) => existing.variants.push(v),
                    None => dirs.push(Dir {
                        path,
                        variants: vec![v],
                    }),
                }
            }
            _ => listed.push(v),
        }
    }
    if listed.is_empty() {
        return Ok((files, dirs, false));
    }

    let entries = match std::fs::read_dir(base.join(&dir.path)) {
        Ok(entries) => entries,
        Err(e) if is_gone(&e) => return Ok((files, dirs, true)),
        Err(e) => return Err(e),
    };
    let parent = match all.checks(depth) {
        true => composed_names(&dir.path),
        false => vec![],
    };
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            // The directory was deleted while this loop was reading it
            Err(e) if is_gone(&e) => break,
            Err(e) => return Err(e),
        };
        let name = entry.file_name();
        // Names that are not UTF-8 cannot be returned as text
        let Some(name) = name.to_str() else { continue };
        let composed = &*compose(name);
        let matching = |last: bool| {
            listed
                .iter()
                .copied()
                .filter(move |&v| is_last(v) == last && variants[v][depth].may_match(composed))
        };
        let may_be_file = matching(true).next().is_some();
        let mut matched: Vec<usize> = matching(false).collect();
        if !matched.is_empty() {
            matched = all.allowed(matched, &parent, composed, depth);
        }
        if !may_be_file && matched.is_empty() {
            continue;
        }
        let kind = kind(&entry)?;
        if kind == Some(Kind::File) && may_be_file {
            files.push(format!("{}{name}", dir.path));
        } else if kind == Some(Kind::Dir) && !matched.is_empty() {
            let path = format!("{}{name}/", dir.path);
            match dirs.iter_mut().find(|d| d.path == path) {
                Some(existing) => existing.variants.extend(matched),
                None => dirs.push(Dir {
                    path,
                    variants: matched,
                }),
            }
        }
    }
    Ok((files, dirs, true))
}
