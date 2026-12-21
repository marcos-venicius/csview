//! What csview remembers between runs that is not a setting (FR-62): the
//! size of the window and the files opened most recently.

use serde::{Deserialize, Serialize};

use super::recent::Recent;

/// The smallest window worth restoring, in logical pixels. A remembered size
/// below it is a mistake rather than a choice.
pub const MIN_WINDOW: (f64, f64) = (480.0, 360.0);

/// The window's size, in logical pixels, and whether it was maximised.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    /// Width of the content area.
    pub width: f64,
    /// Height of the content area.
    pub height: f64,
    /// Whether the window was maximised.
    pub maximized: bool,
}

impl Geometry {
    /// This geometry made to fit: no smaller than [`MIN_WINDOW`] and no
    /// larger than `screen`, when the screen's size is known.
    #[must_use]
    pub fn clamped(self, screen: Option<(f64, f64)>) -> Self {
        let (max_width, max_height) = screen.unwrap_or((f64::INFINITY, f64::INFINITY));
        Self {
            width: self.width.min(max_width).max(MIN_WINDOW.0),
            height: self.height.min(max_height).max(MIN_WINDOW.1),
            maximized: self.maximized,
        }
    }
}

/// What `state.toml` holds.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// The window as it was last closed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<Geometry>,
    /// The files opened most recently, the latest first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub recent: Vec<Recent>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn geometry(width: f64, height: f64) -> Geometry {
        Geometry {
            width,
            height,
            maximized: true,
        }
    }

    #[test]
    fn a_size_that_fits_is_kept() {
        let kept = geometry(800.0, 600.0).clamped(Some((1920.0, 1080.0)));
        assert_eq!(kept, geometry(800.0, 600.0));
    }

    #[test]
    fn too_large_is_cut_to_the_screen() {
        let cut = geometry(3000.0, 2000.0).clamped(Some((1920.0, 1080.0)));
        assert_eq!(cut, geometry(1920.0, 1080.0));
    }

    #[test]
    fn too_small_grows_to_the_minimum() {
        let grown = geometry(100.0, 50.0).clamped(Some((1920.0, 1080.0)));
        assert_eq!(grown, geometry(MIN_WINDOW.0, MIN_WINDOW.1));
    }

    #[test]
    fn an_unknown_screen_limits_nothing() {
        let kept = geometry(5000.0, 4000.0).clamped(None);
        assert_eq!(kept, geometry(5000.0, 4000.0));
    }

    #[test]
    fn maximised_is_kept() {
        let normal = Geometry {
            maximized: false,
            ..geometry(800.0, 600.0)
        };
        assert!(!normal.clamped(None).maximized);
    }

    #[test]
    fn state_round_trips_through_toml() {
        let state = State {
            window: Some(geometry(1100.5, 820.0)),
            recent: vec![Recent {
                path: "/data/a.csv".into(),
                opened: 1_766_000_000,
                options: crate::application::options::FileOptions::default(),
                zoom: crate::application::zoom::Zoom::default(),
            }],
        };
        let text = toml::to_string(&state).unwrap();
        assert_eq!(
            text,
            "[window]\nwidth = 1100.5\nheight = 820.0\nmaximized = true\n\n\
             [[recent]]\npath = \"/data/a.csv\"\nopened = 1766000000\n"
        );
        assert_eq!(toml::from_str::<State>(&text).unwrap(), state);
        assert_eq!(toml::to_string(&State::default()).unwrap(), "");
        assert_eq!(toml::from_str::<State>("").unwrap(), State::default());
    }
}
