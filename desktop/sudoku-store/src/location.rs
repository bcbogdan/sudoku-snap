use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

/// Set to keep saved puzzles in another folder, for example in tests.
pub const DATA_DIR_VARIABLE: &str = "SUDOKU_DATA_DIR";

const FILE: &str = "puzzles.sqlite3";

/// The database in the user's data folder, or `None` if the system names no such folder.
pub fn database_path() -> Option<PathBuf> {
    folder(|name| env::var_os(name).filter(|value| !value.is_empty()))
        .map(|folder| folder.join(FILE))
}

fn folder(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    if let Some(folder) = variable(DATA_DIR_VARIABLE) {
        return Some(folder.into());
    }
    let home = variable("HOME").map(PathBuf::from);
    if cfg!(target_os = "macos") {
        return home.map(|home| home.join("Library/Application Support/Sudoku Snap"));
    }
    // The specification says to ignore relative paths.
    variable("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| Path::is_absolute(path))
        .or_else(|| home.map(|home| home.join(".local/share")))
        .map(|data| data.join("sudoku-snap"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(variables: &[(&str, &str)]) -> Option<PathBuf> {
        folder(|name| {
            let found = variables.iter().find(|(key, _)| *key == name);
            found.map(|(_, value)| value.into())
        })
    }

    #[test]
    fn the_override_wins() {
        let path = with(&[("HOME", "/home/a"), (DATA_DIR_VARIABLE, "/elsewhere")]);
        assert_eq!(path, Some("/elsewhere".into()));
        assert_eq!(with(&[]), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn uses_application_support() {
        let expected = "/Users/a/Library/Application Support/Sudoku Snap";
        assert_eq!(with(&[("HOME", "/Users/a")]), Some(expected.into()));
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn follows_the_xdg_base_directories() {
        let home = ("HOME", "/home/a");
        let default = Some("/home/a/.local/share/sudoku-snap".into());
        assert_eq!(with(&[home]), default);
        assert_eq!(with(&[home, ("XDG_DATA_HOME", "relative")]), default);
        let custom = with(&[home, ("XDG_DATA_HOME", "/data")]);
        assert_eq!(custom, Some("/data/sudoku-snap".into()));
    }
}
