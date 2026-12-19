//! Directory listing, limited to entries the pattern can match.

use super::parallel::parallel_map;
use crate::path_pattern::Segment;
use crate::unicode::compose;
use crate::Error;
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
    pub fn new(path: String, variants: &[Vec<Segment>]) -> Self {
        Self {
            path,
            variants: (0..variants.len()).collect(),
        }
    }
}

/// Lists files that may match any of the variants, below directories that are
/// each `depth` segments down from `base`. Paths are relative to the base, in
/// no particular order.
pub fn list_files(
    base: &Path,
    mut level: Vec<Dir>,
    mut depth: usize,
    variants: &[Vec<Segment>],
    threads: usize,
) -> Result<Vec<String>, Error> {
    let mut files = vec![];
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
            let (found, dirs) = result?;
            files.extend(found);
            level.extend(dirs);
        }
        depth += 1;
    }
    Ok(files)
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

fn list_dir(
    base: &Path,
    dir: &Dir,
    variants: &[Vec<Segment>],
    depth: usize,
) -> io::Result<(Vec<String>, Vec<Dir>)> {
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
        return Ok((files, dirs));
    }

    let entries = match std::fs::read_dir(base.join(&dir.path)) {
        Ok(entries) => entries,
        Err(e) if is_gone(&e) => return Ok((files, dirs)),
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
            listed
                .iter()
                .copied()
                .filter(move |&v| is_last(v) == last && variants[v][depth].may_match(composed))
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
    Ok((files, dirs))
}
