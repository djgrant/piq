//! Directory listing, limited to entries the pattern can match.

use super::parallel::parallel_map;
use crate::path_pattern::{PathPattern, Segment, Values};
use crate::plan::Condition;
use crate::unicode::compose;
use crate::Constraint;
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
    pub fn new(path: String, variants: &Variants<'_>) -> Self {
        Self {
            path,
            variants: (0..variants.segments.len()).collect(),
        }
    }
}

/// The variants of a pattern that the scan can accept, and the scan itself,
/// which is tested on the names of directories. A variant is one way to include
/// or omit the optional parts of the pattern.
pub struct Variants<'a> {
    /// The path segments of each variant
    pub segments: Vec<Vec<Segment>>,
    scan: &'a [Condition],
    /// How many params the pattern has
    params: usize,
    /// Whether the scan can be tested on the names of directories. This is
    /// false when a param may match several directories, because the directory
    /// at a given depth may then belong to a different param than the variant's
    /// segment at that depth
    names: bool,
}

/// What is known about a param from the names of a variant's directories.
#[derive(Clone, Copy)]
pub enum Param<'a> {
    /// The variant does not have the param
    Absent,
    /// The variant has the param, but the names so far do not give its value
    Unknown,
    Known(&'a str),
}

impl<'a> Variants<'a> {
    /// Finds the variants of the pattern, without those that the scan rules
    /// out, such as a variant that lacks a param the scan needs. `exact` gives
    /// the params that the scan limits to a single value.
    pub fn new(pattern: &PathPattern, exact: &[Option<String>], scan: &'a [Condition]) -> Self {
        let params = pattern.params.len();
        let mut tested = vec![false; params];
        for condition in scan {
            mark_tested(condition, &mut tested);
        }
        let segments = pattern
            .variants(exact, &tested)
            .into_iter()
            .filter(|segments| {
                let params = param_slots(segments, params);
                accepts(scan, |index| params[index])
            })
            .collect();
        Self {
            segments,
            scan,
            params,
            names: !pattern.crosses_directories,
        }
    }

    /// Reports whether to test the scan on the names of directories at this
    /// depth of a variant. This is false for the depth of the files, as the
    /// scan is tested on the whole path of each file later.
    pub fn checks(&self, variant: usize, depth: usize) -> bool {
        let segments = &self.segments[variant];
        self.names && depth + 1 < segments.len() && segments[depth].params().next().is_some()
    }

    /// Returns what is known about each param of the pattern when a variant's
    /// first directories have these composed names. Returns `None` when the
    /// variant cannot match the names.
    pub fn params<'n>(
        &self,
        segments: &[Segment],
        names: impl IntoIterator<Item = &'n str>,
    ) -> Option<Vec<Param<'n>>> {
        let mut params = param_slots(segments, self.params);
        for (segment, name) in segments.iter().zip(names) {
            match segment.values(name) {
                Values::Known(values) => {
                    for (index, value) in values {
                        params[index] = Param::Known(value);
                    }
                }
                Values::Unknown => {}
                Values::NoMatch => return None,
            }
        }
        Some(params)
    }

    /// Reports whether the scan may accept files below a directory with this
    /// composed name, at this depth of a variant. `above` is the result of
    /// [`Self::params`] for the directories above it.
    pub fn allows(&self, variant: usize, depth: usize, above: &[Param], name: &str) -> bool {
        if !self.names {
            return true;
        }
        let values = match self.segments[variant][depth].values(name) {
            Values::Known(values) => values,
            Values::Unknown => vec![],
            Values::NoMatch => return false,
        };
        accepts(self.scan, |index| {
            match values.iter().find(|(i, _)| *i == index) {
                Some(&(_, value)) => Param::Known(value),
                None => above[index],
            }
        })
    }
}

/// Returns an entry for each param of the pattern, which is `Unknown` for the
/// tested params in these segments and `Absent` for the others.
fn param_slots<'n>(segments: &[Segment], params: usize) -> Vec<Param<'n>> {
    let mut slots = vec![Param::Absent; params];
    for index in segments.iter().flat_map(Segment::params) {
        slots[index] = Param::Unknown;
    }
    slots
}

/// Reports whether the scan may accept a path, given what is known about its
/// params. This is true when the known values do not decide it.
fn accepts<'p>(scan: &[Condition], param: impl Fn(usize) -> Param<'p>) -> bool {
    let test = |index: usize, constraint: &Constraint| match param(index) {
        Param::Absent => Some(constraint.matches_param(None)),
        Param::Unknown => None,
        Param::Known(value) => Some(constraint.matches_param(Some(value))),
    };
    scan.iter()
        .all(|condition| condition.decide(&test) != Some(false))
}

/// Marks the params that a condition tests, including those in groups.
fn mark_tested(condition: &Condition, tested: &mut [bool]) {
    match condition {
        Condition::Test(index, _) => tested[*index] = true,
        Condition::Any(items) | Condition::All(items) => {
            items.iter().for_each(|item| mark_tested(item, tested))
        }
    }
}

/// Returns the composed names of the directories in a path that ends in `/`.
fn composed_names(path: &str) -> Vec<Cow<'_, str>> {
    path.split_terminator('/').map(compose).collect()
}

/// Files found by [`list_files`].
pub struct Listed {
    /// Paths relative to the base, in no particular order
    pub files: Vec<String>,
    /// How many directories were read
    pub dirs: usize,
}

/// Lists files that may match any of the variants, below directories that are
/// each `depth` segments down from `base`.
pub fn list_files(
    base: &Path,
    mut level: Vec<Dir>,
    mut depth: usize,
    variants: &Variants<'_>,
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
            let (files, dirs, was_read) = result?;
            found.files.extend(files);
            found.dirs += usize::from(was_read);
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
/// itself was read.
fn list_dir(
    base: &Path,
    dir: &Dir,
    all: &Variants<'_>,
    depth: usize,
) -> io::Result<(Vec<String>, Vec<Dir>, bool)> {
    let variants = &all.segments;
    let mut files = vec![];
    let mut dirs: Vec<Dir> = vec![];
    let is_last = |v: usize| variants[v].len() == depth + 1;

    // Directories that the pattern names are entered without listing their
    // parent. Names from a scan are looked up, as macOS and Windows would also
    // open a directory whose name differs in case
    let mut listed: Vec<usize> = vec![];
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

    // Finds the params that the path of `dir` gives, for each variant whose
    // scan is tested on the names in `dir`. This is done once here, not for
    // each entry. Variants that cannot match the path are dropped
    let names = if listed.iter().any(|&v| all.checks(v, depth)) {
        composed_names(&dir.path)
    } else {
        vec![]
    };
    let mut above = vec![None; variants.len()];
    listed.retain(|&v| {
        if !all.checks(v, depth) {
            return true;
        }
        above[v] = all.params(&variants[v], names.iter().map(|name| &**name));
        above[v].is_some()
    });
    let above = &above;
    if listed.is_empty() {
        return Ok((files, dirs, false));
    }

    let entries = match std::fs::read_dir(base.join(&dir.path)) {
        Ok(entries) => entries,
        Err(e) if is_gone(&e) => return Ok((files, dirs, false)),
        Err(e) => return Err(e),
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
            listed.iter().copied().filter(move |&v| {
                is_last(v) == last
                    && variants[v][depth].may_match(composed)
                    && above[v]
                        .as_ref()
                        .is_none_or(|above| all.allows(v, depth, above, composed))
            })
        };
        let may_be_file = matching(true).next().is_some();
        let matched: Vec<usize> = matching(false).collect();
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
