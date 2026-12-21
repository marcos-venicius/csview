//! The files one window holds: a tab each, and which of them is on screen
//! (FR-06 to FR-09). Adapted from mark's tab bookkeeping.
//!
//! A tab holds its content, or nothing while it shows the start screen. The
//! content is whatever the window keeps per file (the open document and how
//! the grid was left); it is generic here so that the bookkeeping can be
//! tested without a window.

use serde::Deserialize;

/// Which tabs a close is about, counted from the tab the user pointed at. The
/// page names it in lower case; an unknown name is no message at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// That tab and no other.
    This,
    /// Every tab but that one.
    Others,
    /// The tabs after it in the strip.
    Right,
    /// The tabs before it.
    Left,
    /// All of them, that one included.
    All,
}

impl Scope {
    /// Whether closing this scope from the tab at `index` closes the one at
    /// `at`.
    const fn closes(self, index: usize, at: usize) -> bool {
        match self {
            Self::This => at == index,
            Self::Others => at != index,
            Self::Right => at > index,
            Self::Left => at < index,
            Self::All => true,
        }
    }
}

/// What a close did, which decides how much of the window is drawn again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// Nothing closed: no such tab, or nothing to close in that direction.
    Nothing,
    /// Tabs behind the one on screen: only the strip changes.
    Behind,
    /// The tab on screen went; another one, or a new empty one, is shown.
    Shown,
}

/// Where a file the user asked for opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// A tab already holds it: show that one (FR-09).
    Forward(usize),
    /// The tab on screen is empty: open it there.
    Here,
    /// The tab on screen holds another file: open it in a new tab.
    NewTab,
}

/// One tab.
#[derive(Debug)]
pub struct Tab<T> {
    /// What the page knows this tab by, for as long as it lives. A place in
    /// the strip will not do: places change with every drag and every close,
    /// and a reply for a tab must never be taken for another's.
    id: u64,
    /// The file it holds, or `None` on the start screen.
    pub content: Option<T>,
}

impl<T> Tab<T> {
    /// What the page knows this tab by.
    #[must_use]
    pub fn id(&self) -> u64 {
        self.id
    }
}

/// Every tab of a window, in strip order, and the one on screen. Never empty:
/// closing the last tab leaves an empty one (FR-07).
#[derive(Debug)]
pub struct Tabs<T> {
    list: Vec<Tab<T>>,
    active: usize,
    /// The id the next tab gets: counted up, never reused.
    next_id: u64,
}

impl<T> Default for Tabs<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Tabs<T> {
    /// One empty tab.
    #[must_use]
    pub fn new() -> Self {
        let mut tabs = Self {
            list: Vec::new(),
            active: 0,
            next_id: 1,
        };
        tabs.push(None);
        tabs
    }

    fn push(&mut self, content: Option<T>) {
        self.list.push(Tab {
            id: self.next_id,
            content,
        });
        self.next_id += 1;
    }

    /// The tab on screen.
    #[must_use]
    pub fn active(&self) -> &Tab<T> {
        &self.list[self.active]
    }

    /// The tab on screen, to change what it holds.
    pub fn active_mut(&mut self) -> &mut Tab<T> {
        &mut self.list[self.active]
    }

    /// Where the tab on screen is in the strip.
    #[must_use]
    pub fn active_index(&self) -> usize {
        self.active
    }

    /// Every tab, in strip order.
    pub fn iter(&self) -> impl Iterator<Item = &Tab<T>> {
        self.list.iter()
    }

    /// Every tab, in strip order, to change what they hold.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Tab<T>> {
        self.list.iter_mut()
    }

    /// The tab with id `id`, to change what it holds.
    pub fn by_id_mut(&mut self, id: u64) -> Option<&mut Tab<T>> {
        self.list.iter_mut().find(|tab| tab.id == id)
    }

    /// The tabs that closing `scope` from the one at `index` would close.
    pub fn closing(&self, index: usize, scope: Scope) -> impl Iterator<Item = &Tab<T>> {
        let count = if index < self.list.len() {
            self.list.len()
        } else {
            0
        };
        self.list[..count]
            .iter()
            .enumerate()
            .filter(move |&(at, _)| scope.closes(index, at))
            .map(|(_, tab)| tab)
    }

    /// Where a file opens: the first tab whose content `holds` it, else the
    /// tab on screen when it is empty, else a new tab.
    pub fn opening(&self, holds: impl Fn(&T) -> bool) -> Opening {
        if let Some(index) = self
            .list
            .iter()
            .position(|tab| tab.content.as_ref().is_some_and(&holds))
        {
            Opening::Forward(index)
        } else if self.active().content.is_none() {
            Opening::Here
        } else {
            Opening::NewTab
        }
    }

    /// A new tab at the end of the strip, shown.
    pub fn add(&mut self, content: Option<T>) {
        self.push(content);
        self.active = self.list.len() - 1;
    }

    /// Shows the tab at `index`, and says whether that changed anything.
    pub fn select(&mut self, index: usize) -> bool {
        if index == self.active || index >= self.list.len() {
            return false;
        }
        self.active = index;
        true
    }

    /// Moves a tab from one place in the strip to another, and says whether
    /// anything moved. The tab on screen stays on screen.
    pub fn reorder(&mut self, from: usize, to: usize) -> bool {
        let count = self.list.len();
        if from == to || from >= count || to >= count {
            return false;
        }
        let shown = self.list[self.active].id;
        let tab = self.list.remove(from);
        self.list.insert(to, tab);
        self.active = self
            .list
            .iter()
            .position(|tab| tab.id == shown)
            .unwrap_or_default();
        true
    }

    /// Closes the tabs `scope` names, counted from the one at `index`.
    pub fn close(&mut self, index: usize, scope: Scope) -> Closed {
        let count = self.list.len();
        if index >= count {
            return Closed::Nothing;
        }
        let gone = |at: usize| scope.closes(index, at);
        let closing = (0..count).filter(|&at| gone(at)).count();
        if closing == 0 {
            return Closed::Nothing;
        }
        if closing == count {
            // A window always has a tab. Closing an empty one that is all
            // there is changes nothing.
            if count == 1 && self.list[0].content.is_none() {
                return Closed::Nothing;
            }
            self.list.clear();
            self.push(None);
            self.active = 0;
            return Closed::Shown;
        }

        let active_gone = gone(self.active);
        // Where a tab that stays ends up: as many places along as there are
        // tabs that stay before it.
        let place = |of: usize| (0..of).filter(|&at| !gone(at)).count();
        let next = if !active_gone {
            place(self.active)
        } else if scope == Scope::This {
            // The neighbour that slid into its place, or the new last one, as
            // a browser picks.
            index.min(count - 2)
        } else {
            // The tab the user pointed at is the one they said to keep.
            place(index)
        };
        let mut at = 0;
        self.list.retain(|_| {
            at += 1;
            !gone(at - 1)
        });
        self.active = next;
        if active_gone {
            Closed::Shown
        } else {
            Closed::Behind
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn would_close(
        tabs: &Tabs<&'static str>,
        index: usize,
        scope: Scope,
    ) -> Vec<Option<&'static str>> {
        tabs.closing(index, scope).map(|tab| tab.content).collect()
    }

    #[test]
    fn says_which_tabs_a_close_would_close() {
        let tabs = tabs(&[Some("a"), Some("b"), None, Some("d")], 0);
        assert_eq!(would_close(&tabs, 1, Scope::This), [Some("b")]);
        assert_eq!(
            would_close(&tabs, 1, Scope::Others),
            [Some("a"), None, Some("d")]
        );
        assert_eq!(would_close(&tabs, 1, Scope::Right), [None, Some("d")]);
        assert_eq!(would_close(&tabs, 1, Scope::Left), [Some("a")]);
        assert_eq!(would_close(&tabs, 1, Scope::All).len(), 4);
        assert_eq!(would_close(&tabs, 4, Scope::All), [], "no tab there");
    }

    #[test]
    fn finds_a_tab_by_its_id() {
        let mut tabs = tabs(&[Some("a"), Some("b")], 0);
        let id = tabs.iter().nth(1).map(Tab::id).expect("a tab");
        let tab = tabs.by_id_mut(id).expect("found");
        tab.content = Some("z");
        assert_eq!(
            tabs.iter().map(|tab| tab.content).collect::<Vec<_>>(),
            [Some("a"), Some("z")]
        );
        assert!(tabs.by_id_mut(99).is_none());
        assert_eq!(tabs.iter_mut().count(), 2);
    }

    /// Tabs holding these names, `None` for an empty one, with `active` shown.
    fn tabs(names: &[Option<&'static str>], active: usize) -> Tabs<&'static str> {
        let mut tabs = Tabs::new();
        tabs.active_mut().content = names[0];
        for &name in &names[1..] {
            tabs.add(name);
        }
        assert!(tabs.select(active) || active == names.len() - 1);
        tabs
    }

    fn names(tabs: &Tabs<&'static str>) -> Vec<&'static str> {
        tabs.iter().map(|tab| tab.content.unwrap_or("-")).collect()
    }

    fn shown(tabs: &Tabs<&'static str>) -> &'static str {
        tabs.active().content.unwrap_or("-")
    }

    const ABCD: [Option<&str>; 4] = [Some("a"), Some("b"), Some("c"), Some("d")];

    #[test]
    fn starts_with_one_empty_tab() {
        let tabs: Tabs<&str> = Tabs::default();
        assert_eq!(tabs.iter().count(), 1);
        assert_eq!(tabs.active_index(), 0);
        assert!(tabs.active().content.is_none());
        assert_eq!(tabs.active().id(), 1);
    }

    #[test]
    fn ids_are_never_reused() {
        let mut tabs = tabs(&ABCD, 0);
        let ids: Vec<u64> = tabs.iter().map(Tab::id).collect();
        assert_eq!(ids, [1, 2, 3, 4]);
        tabs.close(3, Scope::This);
        tabs.add(Some("e"));
        assert_eq!(tabs.active().id(), 5);
        tabs.close(0, Scope::All);
        assert_eq!(tabs.active().id(), 6);
    }

    #[test]
    fn adding_shows_the_new_tab_at_the_end() {
        let mut tabs = tabs(&ABCD, 1);
        tabs.add(Some("e"));
        assert_eq!(names(&tabs), ["a", "b", "c", "d", "e"]);
        assert_eq!(tabs.active_index(), 4);
    }

    #[test]
    fn selecting() {
        let mut tabs = tabs(&ABCD, 0);
        assert!(tabs.select(2));
        assert_eq!(shown(&tabs), "c");
        assert!(!tabs.select(2), "already shown");
        assert!(!tabs.select(4), "no such tab");
        assert_eq!(shown(&tabs), "c");
    }

    #[test]
    fn where_a_file_opens() {
        let holds = |name: &'static str| move |content: &&str| *content == name;
        let full = tabs(&ABCD, 1);
        assert_eq!(full.opening(holds("c")), Opening::Forward(2));
        assert_eq!(full.opening(holds("b")), Opening::Forward(1));
        assert_eq!(full.opening(holds("z")), Opening::NewTab);
        let empty_shown = tabs(&[Some("a"), None, Some("a")], 1);
        assert_eq!(empty_shown.opening(holds("z")), Opening::Here);
        assert_eq!(empty_shown.opening(holds("a")), Opening::Forward(0));
        let empty_behind = tabs(&[None, Some("a")], 1);
        assert_eq!(empty_behind.opening(holds("z")), Opening::NewTab);
    }

    #[test]
    fn reordering_keeps_the_shown_tab_shown() {
        let cases = [
            // (from, to, active before, order after, active after)
            (0, 2, 0, "bcad", 2),
            (0, 2, 1, "bcad", 0),
            (0, 2, 2, "bcad", 1),
            (0, 2, 3, "bcad", 3),
            (3, 1, 3, "adbc", 1),
            (3, 1, 1, "adbc", 2),
            (3, 1, 2, "adbc", 3),
            (3, 1, 0, "adbc", 0),
        ];
        for (from, to, active, order, after) in cases {
            let mut tabs = tabs(&ABCD, active);
            let before = shown(&tabs);
            assert!(tabs.reorder(from, to));
            assert_eq!(names(&tabs).concat(), order, "{from} → {to}");
            assert_eq!(
                tabs.active_index(),
                after,
                "{from} → {to} with {active} shown"
            );
            assert_eq!(shown(&tabs), before);
        }
    }

    #[test]
    fn reordering_nowhere() {
        let mut tabs = tabs(&ABCD, 0);
        assert!(!tabs.reorder(1, 1));
        assert!(!tabs.reorder(4, 0));
        assert!(!tabs.reorder(0, 4));
        assert_eq!(names(&tabs).concat(), "abcd");
    }

    #[test]
    fn closing() {
        use Scope::{All, Left, Others, Right, This};
        let cases = [
            // (index, scope, active before, closed, order after, shown after)
            (1, This, 3, Closed::Behind, "acd", "d"),
            (3, This, 1, Closed::Behind, "abc", "b"),
            (1, This, 1, Closed::Shown, "acd", "c"),
            (3, This, 3, Closed::Shown, "abc", "c"),
            (1, Others, 1, Closed::Behind, "b", "b"),
            (1, Others, 3, Closed::Shown, "b", "b"),
            (1, Right, 0, Closed::Behind, "ab", "a"),
            (1, Right, 1, Closed::Behind, "ab", "b"),
            (1, Right, 3, Closed::Shown, "ab", "b"),
            (2, Left, 3, Closed::Behind, "cd", "d"),
            (2, Left, 2, Closed::Behind, "cd", "c"),
            (2, Left, 0, Closed::Shown, "cd", "c"),
            (3, Right, 0, Closed::Nothing, "abcd", "a"),
            (0, Left, 2, Closed::Nothing, "abcd", "c"),
            (4, This, 0, Closed::Nothing, "abcd", "a"),
            (2, All, 1, Closed::Shown, "-", "-"),
        ];
        for (index, scope, active, closed, order, after) in cases {
            let mut tabs = tabs(&ABCD, active);
            assert_eq!(
                tabs.close(index, scope),
                closed,
                "{scope:?} from {index} with {active} shown"
            );
            assert_eq!(names(&tabs).concat(), order, "{scope:?} from {index}");
            assert_eq!(
                shown(&tabs),
                after,
                "{scope:?} from {index} with {active} shown"
            );
        }
    }

    #[test]
    fn closing_the_last_of_five_shows_the_new_last() {
        let mut five = tabs(&[Some("a"), Some("b"), Some("c"), Some("d"), Some("e")], 4);
        assert_eq!(five.close(4, Scope::This), Closed::Shown);
        assert_eq!(shown(&five), "d");
        assert_eq!(five.active_index(), 3);
    }

    #[test]
    fn closing_the_last_tab_leaves_an_empty_one() {
        let mut one = tabs(&[Some("a")], 0);
        assert_eq!(one.close(0, Scope::This), Closed::Shown);
        assert_eq!(names(&one), ["-"]);
        assert_eq!(one.active_index(), 0);
        assert_eq!(one.close(0, Scope::This), Closed::Nothing);
        assert_eq!(one.close(0, Scope::All), Closed::Nothing);
        assert_eq!(one.close(0, Scope::Others), Closed::Nothing);
        assert_eq!(one.active().id(), 2);
    }

    #[test]
    fn closing_others_from_the_only_tab_does_nothing() {
        let mut one = tabs(&[Some("a")], 0);
        assert_eq!(one.close(0, Scope::Others), Closed::Nothing);
        assert_eq!(names(&one), ["a"]);
    }

    #[test]
    fn closing_all_of_two_empty_tabs_leaves_one() {
        let mut two = tabs(&[None, None], 1);
        assert_eq!(two.close(0, Scope::All), Closed::Shown);
        assert_eq!(two.iter().count(), 1);
        assert_eq!(two.active_index(), 0);
    }
}
