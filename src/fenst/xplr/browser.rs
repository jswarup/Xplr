// browser.rs -----------------------------------------------------------------------------------------------------
use crate::files::Entry;
use std::{
    collections::BTreeSet,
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

/// Owns folder history, loaded entries, filtered view order and current selection.
pub struct Browser {
    _folder: PathBuf,
    _back: Vec<PathBuf>,
    _forward: Vec<PathBuf>,
    _entries: Vec<Entry>,
    _visible: Vec<usize>,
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
        self._visible[pos]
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

    pub fn show_hidden_mut(&mut self) -> &mut bool {
        &mut self._show_hidden
    }

    #[cfg(test)]
    pub fn set_show_hidden(&mut self, show: bool) {
        self._show_hidden = show;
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

    pub fn reveal_start(&mut self) {
        self._reveal = Some(0);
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
    pub fn loaded(&mut self, path: PathBuf, travel: Travel, entries: Vec<Entry>) {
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
        self._entries = entries;
        self.filter();
    }

    pub fn filter(&mut self) {
        let term = self._query.to_lowercase();
        self._visible = self
            ._entries
            .iter()
            .enumerate()
            .filter(|(_, e)| (self._show_hidden || !e.hidden) && e.key.contains(&term))
            .map(|(i, _)| i)
            .collect();
        self.sort_visible();
        self.clear();
        self._reveal = Some(0);
    }

    fn sort_visible(&mut self) {
        self._visible.sort_unstable_by(|&a, &b| {
            let (a, b) = (&self._entries[a], &self._entries[b]);
            let order = match self._sort {
                Sort::Name => a.key.cmp(&b.key),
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
        let paths = self.selection();
        self.sort_visible();
        self.restore(paths);
        self._reveal = self._cursor.or(Some(0));
    }

    pub fn entry(&self, pos: usize) -> &Entry {
        &self._entries[self._visible[pos]]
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

    pub fn restore(&mut self, paths: Vec<PathBuf>) {
        self.clear();
        if paths.is_empty() {
            return;
        }
        let paths: BTreeSet<_> = paths.into_iter().collect();
        for (pos, &idx) in self._visible.iter().enumerate() {
            if paths.contains(&self._entries[idx].path) {
                self._selected.insert(pos);
            }
        }
        self._cursor = self._selected.first().copied();
        self._anchor = self._cursor;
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
