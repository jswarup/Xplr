// browser.rs -----------------------------------------------------------------------------------------------------
use crate::{files::Entry, pedestel::useg::USeg};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

// Folder navigation history, filtering, sorting and selection state.

/// Column used to order visible folder entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Name,
    Modified,
    Kind,
    Size,
}

/// Navigation action that initiated a folder load.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Travel {
    Visit,
    Back,
    Forward,
    Refresh,
}

/// Roles of a selected file in keyboard navigation and Shift selection.
#[derive(Clone, Copy, Default)]
struct SelectionMark {
    cursor: bool,
    anchor: bool,
}

/// Owns folder history, loaded entries, filtered view order and current selection.
pub struct Browser {
    _folder: PathBuf,
    _back: Vec<PathBuf>,
    _forward: Vec<PathBuf>,
    _entries: Vec<Entry>,
    // Both lists index the same entries. Filtering never changes the sidebar's indexes.
    _order: Vec<u32>,
    _visible: Vec<u32>,
    _query: String,
    _show_hidden: bool,
    _sort: Sort,
    _descending: bool,
    // Selection uses positions in the current filtered and sorted list.
    _selected: BTreeSet<usize>,
    _cursor: Option<usize>,
    _anchor: Option<usize>,
    _reveal: Option<usize>,
}

impl Browser {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            _folder: folder,
            _back: vec![],
            _forward: vec![],
            _entries: vec![],
            _order: vec![],
            _visible: vec![],
            _query: String::new(),
            _show_hidden: false,
            _sort: Sort::Name,
            _descending: false,
            _selected: BTreeSet::new(),
            _cursor: None,
            _anchor: None,
            _reveal: None,
        }
    }

    pub fn folder(&self) -> &Path {
        &self._folder
    }

    pub fn back(&self) -> &[PathBuf] {
        &self._back
    }

    pub fn forward(&self) -> &[PathBuf] {
        &self._forward
    }

    pub fn entries(&self) -> &[Entry] {
        &self._entries
    }

    pub fn visible_len(&self) -> usize {
        self._visible.len()
    }

    pub fn visible_entry_index(&self, pos: usize) -> usize {
        self._visible[pos] as usize
    }

    pub fn query(&self) -> &str {
        &self._query
    }

    pub fn query_mut(&mut self) -> &mut String {
        &mut self._query
    }

    pub fn clear_query(&mut self) {
        self._query.clear();
    }

    #[cfg(test)]
    pub fn set_query(&mut self, query: impl Into<String>) {
        self._query = query.into();
    }

    pub fn show_hidden(&self) -> bool {
        self._show_hidden
    }

    // Keep selected entries that remain visible when the user changes the view.
    pub fn set_show_hidden(&mut self, show: bool) {
        self._show_hidden = show;
        self.refilter_selection();
    }

    pub fn sort(&self) -> Sort {
        self._sort
    }

    pub fn descending(&self) -> bool {
        self._descending
    }

    pub fn selected_count(&self) -> usize {
        self._selected.len()
    }

    pub fn has_selection(&self) -> bool {
        !self._selected.is_empty()
    }

    pub fn is_selected(&self, pos: usize) -> bool {
        self._selected.contains(&pos)
    }

    pub fn first_selected(&self) -> Option<usize> {
        self._selected.first().copied()
    }

    pub fn select_all(&mut self) {
        self._selected.extend(0..self._visible.len());
    }

    pub fn reveal_cursor(&mut self) {
        self._reveal = self._cursor;
    }

    pub fn reveal_cursor_or_start(&mut self) {
        self._reveal = self._cursor.or(Some(0));
    }

    pub fn take_reveal(&mut self) -> Option<usize> {
        self._reveal.take()
    }

    // Commit the history change only once the destination has been read.
    pub fn loaded(
        &mut self,
        path: PathBuf,
        travel: Travel,
        entries: Vec<Entry>,
    ) -> Result<(), &'static str> {
        let count = u32::try_from(entries.len())
            .map_err(|_| "This folder contains too many entries to display.")?;
        if travel != Travel::Refresh {
            match travel {
                Travel::Back => {
                    self._forward.push(self._folder.clone());
                    self._back.pop();
                }
                Travel::Forward => {
                    self._back.push(self._folder.clone());
                    self._forward.pop();
                }
                Travel::Visit if self._folder != path => {
                    self._back.push(self._folder.clone());
                    self._forward.clear();
                }
                _ => {}
            }
            self._query.clear();
            self._folder = path;
        }
        // Borrow paths from the previous listing only while rebuilding the view.
        let previous = std::mem::replace(&mut self._entries, entries);
        let mut selected = BTreeMap::new();
        if travel == Travel::Refresh {
            for &pos in &self._selected {
                let path = &previous[self.visible_entry_index(pos)].path;
                selected.insert(path, self.mark(pos));
            }
        }
        self._order = Vec::with_capacity(count as usize);
        USeg::FromLen(count).Traverse(|index| self._order.push(index));
        self.sort_entries();
        self._visible = Vec::with_capacity(count as usize);
        self.filter();
        if travel == Travel::Refresh {
            self.restore_matching(selected.len(), |_, entry| {
                selected.get(&entry.path).copied()
            });
        }
        Ok(())
    }

    // Reuse the sorted order as the query narrows or widens.
    pub fn filter(&mut self) {
        let term = self._query.to_lowercase();
        self._visible.clear();
        self._visible
            .extend(self._order.iter().copied().filter(|&index| {
                let entry = &self._entries[index as usize];
                (self._show_hidden || !entry.hidden)
                    && (term.is_empty() || entry.key.contains(&term))
            }));
        self.clear();
        self._reveal = Some(0);
    }

    // Order all entries, including those the current filter hides.
    fn sort_entries(&mut self) {
        self._order.sort_unstable_by(|&a, &b| {
            let (a, b) = (&self._entries[a as usize], &self._entries[b as usize]);
            let order = match self._sort {
                Sort::Name => std::cmp::Ordering::Equal,
                Sort::Modified => a.modified.cmp(&b.modified),
                Sort::Kind => a.kind.cmp(&b.kind),
                Sort::Size => a.size.cmp(&b.size),
            }
            .then_with(|| a.key.cmp(&b.key))
            .then_with(|| a.path.cmp(&b.path));
            b.folder.cmp(&a.folder).then(if self._descending {
                order.reverse()
            } else {
                order
            })
        });
    }

    pub fn sort_by(&mut self, field: Sort) {
        self._descending = if self._sort == field {
            !self._descending
        } else {
            matches!(field, Sort::Modified | Sort::Size)
        };
        self._sort = field;
        self.sort_entries();
        self.refilter_selection();
    }

    // The old visible positions still identify the selected entries until filter runs.
    fn refilter_selection(&mut self) {
        // Entry indexes remain stable until the next folder load.
        let selected: BTreeMap<_, _> = self
            ._selected
            .iter()
            .map(|&pos| (self._visible[pos], self.mark(pos)))
            .collect();
        self.filter();
        if !selected.is_empty() {
            self.restore_matching(selected.len(), |index, _| selected.get(&index).copied());
        }
    }

    pub fn entry(&self, pos: usize) -> &Entry {
        &self._entries[self.visible_entry_index(pos)]
    }

    pub fn is_pc(&self) -> bool {
        crate::platform::is_pc(&self._folder)
    }

    pub fn parent(&self) -> Option<PathBuf> {
        self._folder
            .parent()
            .map(PathBuf::from)
            .or_else(|| (cfg!(windows) && !self.is_pc()).then(crate::platform::root))
    }

    pub fn selection(&self) -> Vec<PathBuf> {
        self._selected
            .iter()
            .map(|&i| self.entry(i).path.clone())
            .collect()
    }

    // A sidebar preview can refer to a sibling outside the active filter.
    pub fn select_entry(&mut self, index: usize) {
        if let Some(pos) = self.first_selected()
            && self.visible_entry_index(pos) == index
        {
            self.select(pos, false, false);
            self.reveal_cursor();
            return;
        }
        self.restore_matching(1, |id, _| {
            (id as usize == index).then(SelectionMark::default)
        });
    }

    // File operations select their new destinations without carrying over old endpoints.
    pub fn restore<'a>(&mut self, paths: impl Iterator<Item = &'a PathBuf>) {
        let paths: BTreeSet<_> = paths.collect();
        self.restore_matching(paths.len(), |_, entry| {
            paths.contains(&entry.path).then(SelectionMark::default)
        });
    }

    // Record which end of the range this file occupies before the rows move.
    fn mark(&self, pos: usize) -> SelectionMark {
        SelectionMark {
            cursor: self._cursor == Some(pos),
            anchor: self._anchor == Some(pos),
        }
    }

    // Stop scanning as soon as every requested entry has been found.
    fn restore_matching(
        &mut self,
        count: usize,
        matches: impl Fn(u32, &Entry) -> Option<SelectionMark>,
    ) {
        self.clear();
        if count == 0 {
            return;
        }
        USeg::FromLen(self._visible.len() as u32).Span(|pos| {
            let pos = pos as usize;
            let index = self._visible[pos];
            if let Some(mark) = matches(index, &self._entries[index as usize]) {
                self._selected.insert(pos);
                if mark.cursor {
                    self._cursor = Some(pos);
                }
                if mark.anchor {
                    self._anchor = Some(pos);
                }
            }
            self._selected.len() < count
        });
        self._cursor = self._cursor.or_else(|| self.first_selected());
        self._anchor = self._anchor.or(self._cursor);
        self._reveal = self._cursor;
    }

    pub fn clear(&mut self) {
        self._selected.clear();
        self._cursor = None;
        self._anchor = None;
        self._reveal = None;
    }

    pub fn select(&mut self, pos: usize, toggle: bool, extend: bool) {
        if !toggle {
            self._selected.clear();
        }
        if extend {
            let start = *self._anchor.get_or_insert(pos);
            self._selected.extend(start.min(pos)..=start.max(pos));
        } else {
            if !self._selected.insert(pos) {
                self._selected.remove(&pos);
            }
            self._anchor = Some(pos);
        }
        self._cursor = Some(pos);
    }

    pub fn step(&mut self, delta: isize, extend: bool) {
        if self._visible.is_empty() {
            return;
        }
        let pos = self._cursor.map_or(0, |i| {
            i.saturating_add_signed(delta).min(self._visible.len() - 1)
        });
        self.select(pos, false, extend);
        self._reveal = Some(pos);
    }
}

//-------------------------------------------------------------------------------------------------
