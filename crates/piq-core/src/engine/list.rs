//! Directory listing, limited to entries the pattern can match.

use super::parallel::parallel_map;
use crate::path_pattern::Segment;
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
) -> io::Result<Vec<String>> {
    let mut files = vec![];
    while !level.is_empty() {
        let listed = parallel_map(
            &level,
            threads,
            1,
            || (),
            |(), dir| list_dir(base, dir, variants, depth),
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

/// Returns the names of the directories in `dir` that a param may match.
pub fn list_dir_names(dir: &Path) -> io::Result<Vec<String>> {
    let mut names = vec![];
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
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
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok((files, dirs))
        }
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        // Names that are not UTF-8 cannot be returned as text
        let Some(name) = name.to_str() else { continue };
        let matching = |last: bool| {
            listed
                .iter()
                .copied()
                .filter(move |&v| is_last(v) == last && variants[v][depth].may_match(name))
        };
        let kind = entry.file_type()?;
        if kind.is_file() {
            if matching(true).next().is_some() {
                files.push(format!("{}{name}", dir.path));
            }
        } else if kind.is_dir() {
            let matched: Vec<usize> = matching(false).collect();
            if matched.is_empty() {
                continue;
            }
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
