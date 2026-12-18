//! Directory listing, limited to entries the pattern can match.

use super::parallel::parallel_map;
use crate::path_pattern::Segment;
use std::io;
use std::path::Path;

struct Dir {
    /// Path relative to the base, empty or ending in `/`
    path: String,
    /// Indexes of the pattern variants that match every segment so far
    variants: Vec<usize>,
}

/// Lists files under `base` that may match any of the variants. Paths are
/// relative to the base, in no particular order.
pub fn list_files(base: &Path, variants: &[Vec<Segment>], threads: usize) -> io::Result<Vec<String>> {
    // An absent base is most likely a typo, so it is an error. Absent
    // subdirectories only mean that no file matches
    std::fs::read_dir(base)?;

    let mut files = vec![];
    let mut level = vec![Dir { path: String::new(), variants: (0..variants.len()).collect() }];
    let mut depth = 0;
    while !level.is_empty() {
        let listed = parallel_map(&level, threads, 1, || (), |(), dir| {
            list_dir(base, dir, variants, depth)
        });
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

fn list_dir(
    base: &Path,
    dir: &Dir,
    variants: &[Vec<Segment>],
    depth: usize,
) -> io::Result<(Vec<String>, Vec<Dir>)> {
    let mut files = vec![];
    let mut dirs: Vec<Dir> = vec![];
    let is_last = |v: usize| variants[v].len() == depth + 1;

    // Known directory names are entered without listing their parent
    let mut listed = vec![];
    for &v in &dir.variants {
        match variants[v][depth].literal() {
            Some(name) if !is_last(v) => {
                let path = format!("{}{name}/", dir.path);
                match dirs.iter_mut().find(|d| d.path == path) {
                    Some(existing) => existing.variants.push(v),
                    None => dirs.push(Dir { path, variants: vec![v] }),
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
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory) => {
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
                None => dirs.push(Dir { path, variants: matched }),
            }
        }
    }
    Ok((files, dirs))
}
