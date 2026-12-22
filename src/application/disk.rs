//! Whether an open file changed on disk since it was read (FR-52), from what
//! the file system says of it, with no I/O here.

use std::time::SystemTime;

/// What the file system says of a file: enough to tell another file, or the
/// same one written again, from the one read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    /// The file's identity on its device (the inode on Unix): a file saved
    /// through a rename is another one.
    pub id: u64,
    /// Its length in bytes.
    pub len: u64,
    /// When it was last written, where the system says.
    pub modified: Option<SystemTime>,
}

/// How a file on disk stands against the one read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Disk {
    /// The same file, unchanged.
    #[default]
    Same,
    /// Changed, or another file in its place.
    Changed,
    /// No longer there: deleted, or renamed away.
    Gone,
}

impl Disk {
    /// How the file now on disk, `now` (none when there is none), stands
    /// against the one read, `read` (none when it was not read from disk).
    #[must_use]
    pub fn of(read: Option<Stamp>, now: Option<Stamp>) -> Self {
        match (read, now) {
            (_, None) => Self::Gone,
            (Some(read), Some(now)) if read == now => Self::Same,
            _ => Self::Changed,
        }
    }

    /// Its name, as the page has it: none when there is nothing to say.
    #[must_use]
    pub fn name(self) -> Option<&'static str> {
        match self {
            Self::Same => None,
            Self::Changed => Some("changed"),
            Self::Gone => Some("gone"),
        }
    }
}

/// What was found on disk at a file's path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    /// A file, as stamped.
    File(Stamp),
    /// No file.
    Nothing,
}

impl From<Option<Stamp>> for Found {
    fn from(stamp: Option<Stamp>) -> Self {
        stamp.map_or(Self::Nothing, Self::File)
    }
}

/// What the user is told of a file's changes on disk: told once for each
/// change, and not again until the file changes once more.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Watch {
    /// The file as read.
    read: Option<Stamp>,
    /// The file on disk the user was last told of, or kept the changes
    /// over: the same file on disk is not told of again.
    seen: Option<Found>,
    /// What there is to say now.
    shown: Option<Disk>,
}

impl Watch {
    /// The watch of a file read as `read` says.
    #[must_use]
    pub fn new(read: Option<Stamp>) -> Self {
        Self {
            read,
            seen: None,
            shown: None,
        }
    }

    /// The file on disk is now as `now` says (none when it is gone). Says
    /// whether what there is to say changed.
    pub fn found(&mut self, now: Option<Stamp>) -> bool {
        let disk = Disk::of(self.read, now);
        let was = self.shown;
        if disk == Disk::Same {
            self.seen = None;
            self.shown = None;
        } else if self.seen != Some(Found::from(now)) {
            self.seen = Some(Found::from(now));
            self.shown = Some(disk);
        }
        self.shown != was
    }

    /// The user answered (kept the changes, or closed the bar): nothing to
    /// say until the file changes again. Says whether there was anything.
    pub fn dismiss(&mut self) -> bool {
        self.shown.take().is_some()
    }

    /// What there is to say now.
    #[must_use]
    pub fn shown(&self) -> Disk {
        self.shown.unwrap_or(Disk::Same)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn stamp(id: u64, len: u64, seconds: u64) -> Stamp {
        Stamp {
            id,
            len,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)),
        }
    }

    #[test]
    fn a_file_is_the_same_while_nothing_about_it_changed() {
        assert_eq!(
            Disk::of(Some(stamp(1, 10, 5)), Some(stamp(1, 10, 5))),
            Disk::Same
        );
        assert_eq!(
            Disk::of(Some(stamp(1, 10, 5)), Some(stamp(2, 10, 5))),
            Disk::Changed,
            "renamed over"
        );
        assert_eq!(
            Disk::of(Some(stamp(1, 10, 5)), Some(stamp(1, 11, 5))),
            Disk::Changed
        );
        assert_eq!(
            Disk::of(Some(stamp(1, 10, 5)), Some(stamp(1, 10, 6))),
            Disk::Changed
        );
        assert_eq!(Disk::of(Some(stamp(1, 10, 5)), None), Disk::Gone);
        assert_eq!(Disk::of(None, None), Disk::Gone);
        assert_eq!(
            Disk::of(None, Some(stamp(1, 10, 5))),
            Disk::Changed,
            "it was not read"
        );
    }

    #[test]
    fn the_page_names_what_there_is_to_say() {
        assert_eq!(Disk::Same.name(), None);
        assert_eq!(Disk::Changed.name(), Some("changed"));
        assert_eq!(Disk::Gone.name(), Some("gone"));
    }

    #[test]
    fn a_change_is_told_once() {
        let mut watch = Watch::new(Some(stamp(1, 10, 5)));
        assert_eq!(watch.shown(), Disk::Same);
        assert!(!watch.found(Some(stamp(1, 10, 5))), "nothing changed");
        assert!(watch.found(Some(stamp(2, 12, 6))));
        assert_eq!(watch.shown(), Disk::Changed);
        assert!(!watch.found(Some(stamp(2, 12, 6))), "told already");
        assert!(watch.dismiss());
        assert!(!watch.dismiss(), "nothing left to dismiss");
        assert_eq!(watch.shown(), Disk::Same);
        assert!(
            !watch.found(Some(stamp(2, 12, 6))),
            "kept over: not told again"
        );
        assert!(watch.found(Some(stamp(3, 14, 7))), "changed once more");
        assert_eq!(watch.shown(), Disk::Changed);
    }

    #[test]
    fn a_file_gone_and_back() {
        let mut watch = Watch::new(Some(stamp(1, 10, 5)));
        assert!(watch.found(None));
        assert_eq!(watch.shown(), Disk::Gone);
        assert!(watch.found(Some(stamp(2, 10, 6))), "back, but another file");
        assert_eq!(watch.shown(), Disk::Changed);
        assert!(watch.found(Some(stamp(1, 10, 5))), "back as it was read");
        assert_eq!(watch.shown(), Disk::Same);
        assert!(watch.found(None), "gone again is told again");
        watch.dismiss();
        assert!(!watch.found(None));
        assert!(
            !watch.found(Some(stamp(1, 10, 5))),
            "nothing to say either way"
        );
    }
}
