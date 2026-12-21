//! Cells copied from csview, kept on the clipboard after the window closes.
//!
//! On Wayland the clipboard holds no copy of anything: it holds a promise
//! from the program that copied, which is asked for the text when someone
//! pastes. A program that has exited cannot answer, so cells copied and
//! pasted after the window closed would be gone, unless a clipboard manager
//! had taken a copy. So the window hides instead of closing while the text
//! on the clipboard is still csview's, and the process ends once another
//! program takes the clipboard over, which GTK says by dropping what it was
//! handed (see `presentation::window`). The same model wl-copy uses.
//!
//! What is decided here is which copy counts: every copy replaces the one
//! before, and GTK lets go of the old one while it takes the new, so
//! "released" means that the newest copy has gone, not that some copy has.

use std::cell::Cell;

/// Which copy is on the clipboard, told apart from the ones before it.
#[derive(Debug, Default)]
pub struct Ownership {
    /// The copy on the clipboard now, or 0 for none.
    held: Cell<u64>,
    /// The last number given out.
    issued: Cell<u64>,
}

impl Ownership {
    /// A number for a new copy, counted as the one on the clipboard from now.
    pub fn claim(&self) -> u64 {
        let copy = self.issued.get() + 1;
        self.issued.set(copy);
        self.held.set(copy);
        copy
    }

    /// The copy numbered `copy` has left the clipboard. True only when it was
    /// the newest, since only then is the clipboard no longer csview's.
    pub fn release(&self, copy: u64) -> bool {
        if self.held.get() != copy {
            return false;
        }
        self.held.set(0);
        true
    }

    /// Whether a copy from here is still the one on the clipboard.
    #[must_use]
    pub fn holding(&self) -> bool {
        self.held.get() != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second copy replaces the first, and GTK lets go of the first while
    /// it does. Counting that as the clipboard being given up would end a
    /// csview that had closed its window while it still held the newest copy.
    #[test]
    fn only_the_newest_copy_leaving_counts_as_release() {
        let ownership = Ownership::default();
        assert!(!ownership.holding());

        let first = ownership.claim();
        let second = ownership.claim();
        assert_ne!(first, second);

        assert!(
            !ownership.release(first),
            "a replaced copy counted as release"
        );
        assert!(
            ownership.holding(),
            "replacing a copy gave the clipboard up"
        );

        assert!(ownership.release(second));
        assert!(!ownership.holding());
        assert!(!ownership.release(second), "the same copy released twice");
    }
}
