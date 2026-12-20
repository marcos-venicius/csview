//! Where csview keeps its files, following the XDG base directory
//! specification (FR-62).

use std::path::PathBuf;

/// The application's folder under the configuration home:
/// `$XDG_CONFIG_HOME/csview`, or `~/.config/csview`.
pub fn config_dir(lookup: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    base_dir(&lookup, "XDG_CONFIG_HOME", ".config").map(|dir| dir.join("csview"))
}

/// The application's folder under the state home: `$XDG_STATE_HOME/csview`,
/// or `~/.local/state/csview`.
pub fn state_dir(lookup: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    base_dir(&lookup, "XDG_STATE_HOME", ".local/state").map(|dir| dir.join("csview"))
}

/// The folder `variable` names, when it is an absolute path (the
/// specification says to ignore any other value), or else `fallback` under
/// the home folder. `None` when neither is known.
fn base_dir(
    lookup: &impl Fn(&str) -> Option<String>,
    variable: &str,
    fallback: &str,
) -> Option<PathBuf> {
    lookup(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            lookup("HOME")
                .filter(|home| !home.is_empty())
                .map(|home| PathBuf::from(home).join(fallback))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(pairs: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        let pairs = pairs.to_vec();
        move |name| {
            pairs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| (*value).to_owned())
        }
    }

    #[test]
    fn the_variables_win_over_the_home_folder() {
        let lookup = environment(&[
            ("HOME", "/home/ana"),
            ("XDG_CONFIG_HOME", "/cfg"),
            ("XDG_STATE_HOME", "/st"),
        ]);
        assert_eq!(config_dir(&lookup), Some(PathBuf::from("/cfg/csview")));
        assert_eq!(state_dir(&lookup), Some(PathBuf::from("/st/csview")));
    }

    #[test]
    fn the_home_folder_is_the_fallback() {
        let lookup = environment(&[("HOME", "/home/ana")]);
        assert_eq!(
            config_dir(&lookup),
            Some(PathBuf::from("/home/ana/.config/csview"))
        );
        assert_eq!(
            state_dir(&lookup),
            Some(PathBuf::from("/home/ana/.local/state/csview"))
        );
    }

    #[test]
    fn relative_and_empty_values_are_ignored() {
        let lookup = environment(&[
            ("HOME", "/home/ana"),
            ("XDG_CONFIG_HOME", "cfg"),
            ("XDG_STATE_HOME", ""),
        ]);
        assert_eq!(
            config_dir(&lookup),
            Some(PathBuf::from("/home/ana/.config/csview"))
        );
        assert_eq!(
            state_dir(&lookup),
            Some(PathBuf::from("/home/ana/.local/state/csview"))
        );
    }

    #[test]
    fn nothing_without_a_home() {
        assert_eq!(config_dir(environment(&[])), None);
        assert_eq!(state_dir(environment(&[("HOME", "")])), None);
    }
}
