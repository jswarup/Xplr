// history.rs -----------------------------------------------------------------------------------------------------
#![allow(non_snake_case)]

use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;

// Local, most-recent-first histories. The dropdowns borrow these lists and stage one action at a time.

/// The tag also remembers how to reopen a file. Keep existing tags stable on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Folder,
    File,
    Filter,
    Find,
    Replace,
    Create,
    Rename,
    Move,
    Address,
    Image,
    External,
    Archive,
}

impl Kind {
    const ALL: [Self; 12] = [
        Self::Folder,
        Self::File,
        Self::Filter,
        Self::Find,
        Self::Replace,
        Self::Create,
        Self::Rename,
        Self::Move,
        Self::Address,
        Self::Image,
        Self::External,
        Self::Archive,
    ];

    // All file actions share one list. The last successful open determines the action.
    fn List(self) -> usize {
        match self {
            Self::Image | Self::External | Self::Archive => Self::File as usize,
            _ => self as usize,
        }
    }

    pub fn Title(self) -> &'static str {
        match self {
            Self::Folder => "Recent folders",
            Self::File | Self::Image | Self::External | Self::Archive => "Recent files",
            Self::Filter => "Recent filters",
            Self::Find => "Recent searches",
            Self::Replace => "Recent replacements",
            Self::Create => "New folder names",
            Self::Rename => "Rename history",
            Self::Move => "Move destinations",
            Self::Address => "Typed paths",
        }
    }
}

/// One exact input or absolute path and its original use.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    pub value: String,
}

/// Owns distinct values per field and tracks whether the local copy needs saving.
#[derive(Default)]
pub struct History {
    _lists: [Vec<Item>; 9],
    _dirty: bool,
}

impl History {
    pub fn Len(&self, kind: Kind) -> usize {
        self._lists[kind.List()].len()
    }

    pub fn At(&self, kind: Kind, index: usize) -> &Item {
        &self._lists[kind.List()][index]
    }

    // Preserve spaces, backslashes, case and replacement syntax exactly as entered.
    pub fn Remember(&mut self, kind: Kind, value: &str) {
        if value.is_empty() {
            return;
        }
        let list = &mut self._lists[kind.List()];
        if list
            .first()
            .is_some_and(|item| item.kind == kind && item.value == value)
        {
            return;
        }
        let value = if let Some(pos) = list.iter().position(|item| item.value == value) {
            list.remove(pos).value
        } else {
            value.to_owned()
        };
        list.insert(0, Item { kind, value });
        self._dirty = true;
    }

    // Never turn an unrepresentable path into a different path through lossy conversion.
    pub fn Visit(&mut self, kind: Kind, path: &Path) {
        if path.is_absolute()
            && let Some(value) = path.to_str()
        {
            self.Remember(kind, value);
        }
    }

    // Delete only the selected row, leaving the active field and other lists alone.
    pub fn Remove(&mut self, kind: Kind, index: usize) {
        self._lists[kind.List()].remove(index);
        self._dirty = true;
    }

    pub fn Clear(&mut self, kind: Kind) {
        self._lists[kind.List()].clear();
        self._dirty = true;
    }

    // A failed write is reported once and retried on the next actual change.
    pub fn TakeChanges(&mut self) -> bool {
        std::mem::take(&mut self._dirty)
    }

    // Length-prefixed UTF-8 preserves arbitrary input without escaping delimiters.
    pub fn Load(path: &Path) -> io::Result<Self> {
        let mut history = Self::default();
        let mut file = match fs::File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(history),
            Err(e) => return Err(e),
        };
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid Xplr history");
        let mut rest = data.strip_prefix(b"XPLR1").ok_or_else(invalid)?;
        while !rest.is_empty() {
            let (header, body) = rest.split_at_checked(5).ok_or_else(invalid)?;
            let kind = *Kind::ALL.get(header[0] as usize).ok_or_else(invalid)?;
            let len = u32::from_le_bytes(header[1..].try_into().unwrap()) as usize;
            let (bytes, tail) = body.split_at_checked(len).ok_or_else(invalid)?;
            let value = std::str::from_utf8(bytes).map_err(|_| invalid())?;
            if value.is_empty()
                || (matches!(
                    kind,
                    Kind::File | Kind::External | Kind::Image | Kind::Folder | Kind::Archive
                ) && !Path::new(value).is_absolute())
            {
                return Err(invalid());
            }
            history._lists[kind.List()].push(Item {
                kind,
                value: value.into(),
            });
            rest = tail;
        }
        Ok(history)
    }

    // Publish a complete snapshot in the settings directory, keeping the previous file on failure.
    pub fn Save(&mut self, path: &Path) -> io::Result<()> {
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("Missing settings folder"))?;
        fs::create_dir_all(parent)?;
        let mut temp = NamedTempFile::new_in(parent)?;
        {
            let mut out = io::BufWriter::new(&mut temp);
            out.write_all(b"XPLR1")?;
            for item in self._lists.iter().flatten() {
                let len = u32::try_from(item.value.len()).map_err(io::Error::other)?;
                out.write_all(&[item.kind as u8])?;
                out.write_all(&len.to_le_bytes())?;
                out.write_all(item.value.as_bytes())?;
            }
            out.flush()?;
        }
        temp.persist(path).map_err(|err| err.error)?;
        self._dirty = false;
        Ok(())
    }
}

//-------------------------------------------------------------------------------------------------
