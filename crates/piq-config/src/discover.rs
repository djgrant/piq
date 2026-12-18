use crate::generator::CONFIG_NAMES;
use std::path::{Path, PathBuf};

/// Finds the nearest config file, searching upwards from a directory. When a
/// directory has several, the first in [`CONFIG_NAMES`] is used.
pub fn find_config(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .flat_map(|dir| CONFIG_NAMES.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file())
}
