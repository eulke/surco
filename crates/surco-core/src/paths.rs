//! A path as a reader reads it: as short as it can be and still name one
//! file.

use std::path::Path;

use crate::glyphs::HOME;

/// `path` as a line shows it: relative to `cwd` when it is under it,
/// under the home mark when it is under `home`, and whole otherwise.
#[must_use]
pub fn shown(path: &Path, cwd: &Path, home: Option<&Path>) -> String {
    if let Ok(inside) = path.strip_prefix(cwd) {
        return match inside.as_os_str().is_empty() {
            true => ".".to_string(),
            false => inside.display().to_string(),
        };
    }
    from_home(path, home)
}

/// `path` as a line shows it where nothing is read relative to a directory, as a place a
/// whole screen stands in: under the home mark when it is under `home`, and whole
/// otherwise. Not [`shown`], which shortens a path under the directory it is read from.
#[must_use]
pub fn from_home(path: &Path, home: Option<&Path>) -> String {
    if let Some(under) = home.and_then(|home| path.strip_prefix(home).ok()) {
        return Path::new(&HOME.to_string())
            .join(under)
            .display()
            .to_string();
    }
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use std::path::{MAIN_SEPARATOR_STR, PathBuf};

    use super::*;

    /// `text` with the host's separator, so each case reads the same on every host.
    fn native(text: &str) -> String {
        text.replace('/', MAIN_SEPARATOR_STR)
    }

    fn path(text: &str) -> PathBuf {
        PathBuf::from(native(text))
    }

    #[test]
    fn a_path_is_shown_as_short_as_it_names_one_file() {
        let (cwd, home) = (path("/home/ana/repo"), path("/home/ana"));
        let shown = |text: &str| shown(&path(text), &cwd, Some(&home));
        assert_eq!(shown("/home/ana/repo/src/lib.rs"), native("src/lib.rs"));
        assert_eq!(shown("/home/ana/repo"), ".");
        assert_eq!(shown("/home/ana/.surco/runs/X"), native("~/.surco/runs/X"));
        assert_eq!(shown("/var/log/x"), native("/var/log/x"));
    }

    #[test]
    fn a_place_is_shown_from_the_home_whatever_directory_it_is_read_from() {
        let home = path("/home/ana");
        assert_eq!(
            from_home(&path("/home/ana/repo"), Some(&home)),
            native("~/repo")
        );
        assert_eq!(
            from_home(&path("/cut/worktree"), Some(&home)),
            native("/cut/worktree")
        );
    }

    #[test]
    fn paths_without_home_or_at_home_root_behave_consistently() {
        let home = path("/home/ana");
        assert_eq!(
            from_home(&path("/home/ana/repo"), None),
            native("/home/ana/repo")
        );
        assert_eq!(from_home(&home, Some(&home)), native("~/"));
        assert_eq!(
            shown(&path("/home/ana/repo"), &path("/other"), None),
            native("/home/ana/repo")
        );
    }
}
