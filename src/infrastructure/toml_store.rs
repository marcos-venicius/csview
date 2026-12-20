//! Values kept in TOML files: the settings and the window state (FR-62).

use std::fmt;
use std::fs;
use std::io;
use std::marker::PhantomData;
use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;

use super::atomic_file::write_atomically;
use crate::application::ports::Store;

/// A value of type `T` kept in one TOML file.
pub struct TomlStore<T> {
    path: PathBuf,
    value: PhantomData<fn() -> T>,
}

impl<T> TomlStore<T> {
    /// A store kept at `path`, which need not exist yet.
    #[must_use]
    pub const fn new(path: PathBuf) -> Self {
        Self {
            path,
            value: PhantomData,
        }
    }
}

impl<T> fmt::Debug for TomlStore<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TomlStore")
            .field("path", &self.path)
            .finish()
    }
}

impl<T: Serialize + DeserializeOwned + Default> Store<T> for TomlStore<T> {
    /// A missing, unreadable or invalid file gives the default value: a
    /// broken settings file must not keep the window from opening.
    fn load(&self) -> T {
        fs::read_to_string(&self.path)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    fn save(&self, value: &T) -> io::Result<()> {
        let text = toml::to_string(value).map_err(io::Error::other)?;
        write_atomically(&self.path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::settings::{Language, Settings, Theme};
    use crate::infrastructure::test_support::TempPath;

    #[test]
    fn a_missing_file_gives_the_default() {
        let folder = TempPath::new();
        let store = TomlStore::<Settings>::new(folder.0.join("config.toml"));
        assert_eq!(store.load(), Settings::default());
    }

    #[test]
    fn saves_and_loads() -> io::Result<()> {
        let folder = TempPath::new();
        let path = folder.0.join("config.toml");
        let store = TomlStore::<Settings>::new(path.clone());
        let settings = Settings {
            language: Some(Language::PtBr),
            theme: Theme::SerenoLight,
            ..Settings::default()
        };
        store.save(&settings)?;
        assert_eq!(
            fs::read_to_string(&path)?,
            "language = \"pt-BR\"\ntheme = \"sereno-light\"\n"
        );
        assert_eq!(store.load(), settings);
        Ok(())
    }

    #[test]
    fn an_invalid_file_gives_the_default() -> io::Result<()> {
        let folder = TempPath::new();
        let path = folder.0.join("config.toml");
        fs::create_dir_all(&folder.0)?;
        fs::write(&path, "theme = \"purple\"\n")?;
        let store = TomlStore::<Settings>::new(path);
        assert_eq!(store.load(), Settings::default());
        Ok(())
    }

    #[test]
    fn shows_its_path() {
        let store = TomlStore::<Settings>::new(PathBuf::from("/x/config.toml"));
        assert_eq!(
            format!("{store:?}"),
            "TomlStore { path: \"/x/config.toml\" }"
        );
    }
}
