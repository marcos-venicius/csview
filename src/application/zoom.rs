//! How large a file's grid is drawn (FR-57): from 50% to 200%, in steps of
//! 10%, remembered with the file in the recent list.

use serde::{Deserialize, Serialize};

/// The smallest zoom, in percent.
const MIN: u16 = 50;
/// The largest zoom, in percent.
const MAX: u16 = 200;
/// How far one step goes, in percent.
const STEP: u16 = 10;
/// A file never zoomed.
const NORMAL: u16 = 100;

/// A zoom level, always one of the steps between [`MIN`] and [`MAX`].
/// Written as its percent; a number read that is not a step becomes the
/// nearest one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u16", into = "u16")]
pub struct Zoom(u16);

/// What the user asked of the zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ZoomChange {
    /// One step larger (`Ctrl +`, Ctrl + wheel up).
    In,
    /// One step smaller (`Ctrl -`, Ctrl + wheel down).
    Out,
    /// Back to 100% (`Ctrl 0`).
    Reset,
}

impl Zoom {
    /// The level, in percent.
    #[must_use]
    pub const fn percent(self) -> u16 {
        self.0
    }

    /// The level after `change`, which stays put at either end.
    #[must_use]
    pub fn changed(self, change: ZoomChange) -> Self {
        match change {
            ZoomChange::In => Self::from(self.0.saturating_add(STEP)),
            ZoomChange::Out => Self::from(self.0.saturating_sub(STEP)),
            ZoomChange::Reset => Self::default(),
        }
    }

    /// Whether it is 100%, which the recent list leaves unwritten.
    #[must_use]
    pub fn is_normal(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for Zoom {
    fn default() -> Self {
        Self(NORMAL)
    }
}

impl From<u16> for Zoom {
    fn from(percent: u16) -> Self {
        let kept = percent.clamp(MIN, MAX);
        Self((kept + STEP / 2) / STEP * STEP)
    }
}

impl From<Zoom> for u16 {
    fn from(zoom: Zoom) -> Self {
        zoom.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(from: Zoom, change: ZoomChange, times: usize) -> Vec<u16> {
        std::iter::successors(Some(from), |zoom| Some(zoom.changed(change)))
            .skip(1)
            .take(times)
            .map(Zoom::percent)
            .collect()
    }

    #[test]
    fn a_file_starts_at_100() {
        assert_eq!(Zoom::default().percent(), 100);
        assert!(Zoom::default().is_normal());
        assert!(!Zoom::from(110).is_normal());
    }

    #[test]
    fn steps_of_ten_from_50_to_200() {
        assert_eq!(
            levels(Zoom::default(), ZoomChange::In, 11),
            [110, 120, 130, 140, 150, 160, 170, 180, 190, 200, 200]
        );
        assert_eq!(
            levels(Zoom::default(), ZoomChange::Out, 6),
            [90, 80, 70, 60, 50, 50]
        );
    }

    #[test]
    fn reset_goes_back_to_100() {
        assert_eq!(Zoom::from(170).changed(ZoomChange::Reset).percent(), 100);
        assert_eq!(Zoom::from(50).changed(ZoomChange::Reset).percent(), 100);
    }

    #[test]
    fn a_number_read_becomes_the_nearest_step() {
        let read = |percent: u16| Zoom::from(percent).percent();
        assert_eq!(read(0), 50);
        assert_eq!(read(49), 50);
        assert_eq!(read(50), 50);
        assert_eq!(read(104), 100);
        assert_eq!(read(105), 110);
        assert_eq!(read(200), 200);
        assert_eq!(read(201), 200);
        assert_eq!(read(u16::MAX), 200);
    }

    #[test]
    fn written_and_read_as_its_percent() {
        #[derive(Serialize, Deserialize)]
        struct File {
            zoom: Zoom,
        }
        let text = toml::to_string(&File {
            zoom: Zoom::from(130),
        })
        .unwrap();
        assert_eq!(text, "zoom = 130\n");
        let read: File = toml::from_str("zoom = 133").unwrap();
        assert_eq!(read.zoom.percent(), 130);
    }

    #[test]
    fn a_change_is_read_by_its_name() {
        #[derive(Deserialize)]
        struct Asked {
            change: ZoomChange,
        }
        let read = |text: &str| serde_json::from_str::<Asked>(text).unwrap().change;
        assert_eq!(read(r#"{"change":"in"}"#), ZoomChange::In);
        assert_eq!(read(r#"{"change":"out"}"#), ZoomChange::Out);
        assert_eq!(read(r#"{"change":"reset"}"#), ZoomChange::Reset);
    }
}
