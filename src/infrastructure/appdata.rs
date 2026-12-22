//! Where csview keeps its files on Windows (NFR-12, FR-62): the settings
//! under the roaming application data folder, which follows the user from
//! machine to machine, and the state (recent files, the window's size)
//! under the local one, which belongs to this machine.

use std::path::PathBuf;

/// The application's folder for its settings: `%APPDATA%\csview`.
pub fn config_dir(lookup: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    folder(&lookup, "APPDATA")
}

/// The application's folder for its state: `%LOCALAPPDATA%\csview`.
pub fn state_dir(lookup: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    folder(&lookup, "LOCALAPPDATA")
}

/// `csview` under the folder `variable` names; `None` when it names none.
fn folder(lookup: &impl Fn(&str) -> Option<String>, variable: &str) -> Option<PathBuf> {
    lookup(variable)
        .filter(|value| !value.is_empty())
        .map(|value| PathBuf::from(value).join("csview"))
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
    fn settings_go_under_the_roaming_folder_and_state_under_the_local_one() {
        let lookup = environment(&[
            ("APPDATA", r"C:\Users\ana\AppData\Roaming"),
            ("LOCALAPPDATA", r"C:\Users\ana\AppData\Local"),
        ]);
        assert_eq!(
            config_dir(&lookup),
            Some(PathBuf::from(r"C:\Users\ana\AppData\Roaming").join("csview"))
        );
        assert_eq!(
            state_dir(&lookup),
            Some(PathBuf::from(r"C:\Users\ana\AppData\Local").join("csview"))
        );
    }

    #[test]
    fn no_folder_when_the_variable_is_missing_or_empty() {
        assert_eq!(config_dir(environment(&[])), None);
        assert_eq!(state_dir(environment(&[("LOCALAPPDATA", "")])), None);
        assert_eq!(
            config_dir(environment(&[("LOCALAPPDATA", r"C:\x")])),
            None,
            "the other folder is not this one"
        );
    }
}
