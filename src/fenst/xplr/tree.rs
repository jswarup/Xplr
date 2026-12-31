use crate::{browser::Browser, files, platform};
use eframe::egui::Context;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

type Children = Vec<(PathBuf, bool)>;

fn active_child(children: &[(PathBuf, bool)], next: &Path) -> Option<usize> {
    // Windows also supports case-sensitive directories. Prefer an exact match.
    let exact = children.iter().position(|(child, _)| child == next);
    #[cfg(windows)]
    let exact = exact.or_else(|| {
        children
            .iter()
            .position(|(child, _)| platform::same_folder_spelling(child, next))
    });
    exact
}

enum Branch {
    Reading(Receiver<Result<Children, String>>),
    Ready(Children),
    Error(String),
}

#[test]
fn distinct_folder_names_prefer_the_exact_match() {
    let children = vec![
        (PathBuf::from("Docs"), false),
        (PathBuf::from("docs"), false),
    ];
    assert_eq!(active_child(&children, Path::new("docs")), Some(1));
    assert_eq!(
        active_child(&children[..1], Path::new("docs")),
        cfg!(windows).then_some(0)
    );
}

#[derive(Clone, Debug)]
pub enum Node {
    Folder(PathBuf),
    File(usize),
    Note(String),
}

#[derive(Clone, Debug)]
pub struct Row {
    pub node: Node,
    pub depth: usize,
}

#[derive(Default)]
pub struct FolderTree {
    expanded: HashSet<PathBuf>,
    branches: HashMap<PathBuf, Branch>,
    active_file: Option<PathBuf>,
    hidden: bool,
    dirty: bool,
    focus_current: bool,
    pub rows: Vec<Row>,
    pub reveal: Option<usize>,
}

impl FolderTree {
    #[cfg(test)]
    pub fn loading(&self) -> bool {
        self.branches
            .values()
            .any(|b| matches!(b, Branch::Reading(_)))
    }

    pub fn expanded(&self, path: &Path) -> bool {
        self.expanded.contains(path)
    }

    fn expand_to(&mut self, folder: &Path) {
        self.expanded.insert(platform::root());
        self.expanded.extend(folder.ancestors().map(PathBuf::from));
    }

    pub fn loaded(&mut self, b: &Browser, refresh: bool) {
        if refresh {
            self.branches.clear();
        }
        self.expand_to(&b.folder);
        let mut dirs: Vec<_> = b.entries.iter().filter(|e| e.folder).collect();
        dirs.sort_by_key(|e| &e.key);
        let children = dirs
            .into_iter()
            .map(|e| (e.path.clone(), e.hidden))
            .collect();
        self.branches
            .insert(b.folder.clone(), Branch::Ready(children));
        self.focus_current = true;
        self.dirty = true;
    }

    pub fn toggle(&mut self, path: &Path) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.into());
            if matches!(self.branches.get(path), Some(Branch::Error(_))) {
                self.branches.remove(path);
            }
        }
        self.dirty = true;
    }

    pub fn sync(&mut self, ctx: &Context, b: &Browser, view: Option<&Path>) {
        let switched = self.active_file.as_deref() != view;
        if switched || self.hidden != b.show_hidden {
            self.active_file = view.map(PathBuf::from);
            self.hidden = b.show_hidden;
            if view.is_some() {
                self.expand_to(&b.folder);
            }
            self.focus_current = true;
            self.dirty = true;
        }
        for (path, branch) in &mut self.branches {
            if let Branch::Reading(rx) = branch {
                *branch = match rx.try_recv() {
                    Ok(Ok(dirs)) => Branch::Ready(dirs),
                    Ok(Err(err)) => Branch::Error(err),
                    Err(TryRecvError::Empty) => continue,
                    Err(TryRecvError::Disconnected) => {
                        Branch::Error("Could not load folder".into())
                    }
                };
                if b.folder.starts_with(path) {
                    self.focus_current = true;
                }
                self.dirty = true;
            }
        }
        if !self.dirty {
            return;
        }
        self.dirty = false;
        self.rows.clear();
        self.reveal = None;
        let mut stack = vec![(platform::root(), 0)];
        while let Some((path, depth)) = stack.pop() {
            let current = path == b.folder;
            if current && self.focus_current {
                self.reveal = Some(self.rows.len());
            }
            self.rows.push(Row {
                node: Node::Folder(path.clone()),
                depth,
            });
            if !self.expanded(&path) {
                continue;
            }
            let depth = depth + 1;

            if current && view.is_some() {
                // The filename filter belongs to the folder listing, not the file switcher.
                let mut files: Vec<_> = b
                    .entries
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| {
                        !e.folder && (!e.hidden || b.show_hidden || view == Some(&e.path))
                    })
                    .collect();
                files.sort_by_key(|(_, e)| &e.key);
                for (index, entry) in files {
                    if self.focus_current && Some(entry.path.as_path()) == view {
                        self.reveal = Some(self.rows.len());
                    }
                    self.rows.push(Row {
                        node: Node::File(index),
                        depth,
                    });
                }
            }

            let branch = self.branches.entry(path.clone()).or_insert_with(|| {
                let (tx, rx) = mpsc::channel();
                let folder = path.clone();
                let ctx = ctx.clone();
                thread::spawn(move || {
                    let _ = tx.send(files::folders(&folder).map_err(|e| e.to_string()));
                    ctx.request_repaint();
                });
                Branch::Reading(rx)
            });
            // Show the active path immediately, even through hidden or unreadable ancestors.
            let next = b.folder.ancestors().find(|p| {
                p.parent() == Some(path.as_path())
                    || (platform::is_pc(&path) && p.parent().is_none() && !platform::is_pc(p))
            });
            let mut missing = next;
            match branch {
                Branch::Ready(children) => {
                    let active = next.and_then(|p| active_child(children, p));
                    for (index, (child, hidden)) in children.iter().enumerate().rev() {
                        if Some(index) == active
                            && let Some(path) = missing.take()
                        {
                            // Keep the same keys as expand_to and the browser's entries.
                            stack.push((path.to_owned(), depth));
                        } else if !*hidden || b.show_hidden {
                            stack.push((child.clone(), depth));
                        }
                    }
                }
                Branch::Reading(_) if next.is_none() => self.rows.push(Row {
                    node: Node::Note("Loading…".into()),
                    depth,
                }),
                Branch::Error(e) => self.rows.push(Row {
                    node: Node::Note(e.clone()),
                    depth,
                }),
                _ => {}
            }
            if let Some(child) = missing {
                stack.push((child.to_owned(), depth));
            }
        }
        self.focus_current = false;
    }
}
