use crate::files::Entry;
use std::{collections::BTreeSet, path::PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Name,
    Modified,
    Kind,
    Size,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Travel {
    Visit,
    Back,
    Forward,
    Refresh,
}

pub struct Browser {
    pub folder: PathBuf,
    pub back: Vec<PathBuf>,
    pub forward: Vec<PathBuf>,
    pub entries: Vec<Entry>,
    pub visible: Vec<usize>,
    pub query: String,
    pub show_hidden: bool,
    pub sort: Sort,
    pub descending: bool,
    // Selection uses positions in the current filtered and sorted list.
    pub selected: BTreeSet<usize>,
    pub cursor: Option<usize>,
    anchor: Option<usize>,
    pub reveal: Option<usize>,
}

impl Browser {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            back: vec![],
            forward: vec![],
            entries: vec![],
            visible: vec![],
            query: String::new(),
            show_hidden: false,
            sort: Sort::Name,
            descending: false,
            selected: BTreeSet::new(),
            cursor: None,
            anchor: None,
            reveal: None,
        }
    }

    // Commit the history change only once the destination has been read.
    pub fn loaded(&mut self, path: PathBuf, travel: Travel, entries: Vec<Entry>) {
        if travel != Travel::Refresh {
            match travel {
                Travel::Back => {
                    self.forward.push(self.folder.clone());
                    self.back.pop();
                }
                Travel::Forward => {
                    self.back.push(self.folder.clone());
                    self.forward.pop();
                }
                Travel::Visit if self.folder != path => {
                    self.back.push(self.folder.clone());
                    self.forward.clear();
                }
                _ => {}
            }
            self.query.clear();
            self.folder = path;
        }
        self.entries = entries;
        self.filter();
    }

    pub fn filter(&mut self) {
        let term = self.query.to_lowercase();
        self.visible = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, e)| (self.show_hidden || !e.hidden) && e.key.contains(&term))
            .map(|(i, _)| i)
            .collect();
        self.sort_visible();
        self.clear();
        self.reveal = Some(0);
    }

    fn sort_visible(&mut self) {
        self.visible.sort_unstable_by(|&a, &b| {
            let (a, b) = (&self.entries[a], &self.entries[b]);
            let order = match self.sort {
                Sort::Name => a.key.cmp(&b.key),
                Sort::Modified => a.modified.cmp(&b.modified),
                Sort::Kind => a.kind.cmp(&b.kind),
                Sort::Size => a.size.cmp(&b.size),
            }
            .then_with(|| a.key.cmp(&b.key))
            .then_with(|| a.path.cmp(&b.path));
            b.folder.cmp(&a.folder).then(if self.descending {
                order.reverse()
            } else {
                order
            })
        });
    }

    pub fn sort_by(&mut self, field: Sort) {
        self.descending = if self.sort == field {
            !self.descending
        } else {
            matches!(field, Sort::Modified | Sort::Size)
        };
        self.sort = field;
        let paths = self.selection();
        self.sort_visible();
        self.restore(paths);
        self.reveal = self.cursor.or(Some(0));
    }

    pub fn entry(&self, pos: usize) -> &Entry {
        &self.entries[self.visible[pos]]
    }

    pub fn is_pc(&self) -> bool {
        crate::platform::is_pc(&self.folder)
    }

    pub fn parent(&self) -> Option<PathBuf> {
        self.folder
            .parent()
            .map(PathBuf::from)
            .or_else(|| (cfg!(windows) && !self.is_pc()).then(crate::platform::root))
    }

    pub fn selection(&self) -> Vec<PathBuf> {
        self.selected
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
        for (pos, &idx) in self.visible.iter().enumerate() {
            if paths.contains(&self.entries[idx].path) {
                self.selected.insert(pos);
            }
        }
        self.cursor = self.selected.first().copied();
        self.anchor = self.cursor;
        self.reveal = self.cursor;
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.cursor = None;
        self.anchor = None;
        self.reveal = None;
    }

    pub fn select(&mut self, pos: usize, toggle: bool, extend: bool) {
        if !toggle {
            self.selected.clear();
        }
        if extend {
            let start = *self.anchor.get_or_insert(pos);
            self.selected.extend(start.min(pos)..=start.max(pos));
        } else {
            if !self.selected.insert(pos) {
                self.selected.remove(&pos);
            }
            self.anchor = Some(pos);
        }
        self.cursor = Some(pos);
    }

    pub fn step(&mut self, delta: isize, extend: bool) {
        if self.visible.is_empty() {
            return;
        }
        let pos = self.cursor.map_or(0, |i| {
            i.saturating_add_signed(delta).min(self.visible.len() - 1)
        });
        self.select(pos, false, extend);
        self.reveal = Some(pos);
    }
}
