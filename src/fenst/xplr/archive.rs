// archive.rs -----------------------------------------------------------------------------------------------------
#![allow(non_snake_case)]

use crate::files::Entry;
use chrono::{Local, TimeZone};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
    time::SystemTime,
};
use zip::ZipArchive;

// ZIP paths below the archive file are browser addresses only. Never extract a member to disk.

// A case-insensitive suffix identifies candidates for opening from the file listing.
pub fn Supported(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

// Resolve typed paths, history destinations and sidebar expansions on the loader thread.
// A real directory with a .zip suffix remains a normal folder.
pub fn Root(path: &Path) -> Option<&Path> {
    let candidates: Vec<_> = path.ancestors().filter(|p| Supported(p)).collect();
    candidates.into_iter().rev().find(|p| p.is_file())
}

// Interpret both ZIP separators consistently and reject ambiguous or escaping addresses.
fn Member(name: &str) -> Option<PathBuf> {
    if name.starts_with(['/', '\\']) || name.contains([':', '\0']) {
        return None;
    }
    let mut path = PathBuf::new();
    for part in name.split(['/', '\\']) {
        match part {
            ".." => {
                return None;
            }
            "" | "." => continue,
            _ => path.push(part),
        }
    }
    (!path.as_os_str().is_empty()).then_some(path)
}

// The DOS date stored in a ZIP has no time zone.
fn Modified(date: zip::DateTime) -> Option<SystemTime> {
    Local
        .with_ymd_and_hms(
            date.year().into(),
            date.month().into(),
            date.day().into(),
            date.hour().into(),
            date.minute().into(),
            date.second().into(),
        )
        .earliest()
        .map(Into::into)
}

// Read only the central directory. Many ZIP writers omit records for parent folders.
pub fn List(root: &Path, folder: &Path) -> io::Result<Vec<Entry>> {
    let archive = ZipArchive::new(BufReader::new(File::open(root)?))?;
    let prefix = folder.strip_prefix(root).map_err(io::Error::other)?;
    let mut found = prefix.as_os_str().is_empty();
    let mut children = BTreeMap::<String, Entry>::new();
    for (index, name) in archive.file_names().enumerate() {
        let Some(path) = Member(&name?) else {
            continue;
        };
        let Ok(relative) = path.strip_prefix(prefix) else {
            continue;
        };
        let file = archive.by_index_data(index)?;
        let mut parts = relative.iter();
        let Some(first) = parts.next() else {
            found |= file.is_dir();
            continue;
        };
        found = true;
        let implicit = parts.next().is_some();
        let directory = implicit || file.is_dir();
        let name = first.to_string_lossy();
        // Prefer directories to conflicting files and explicit metadata to inferred parents.
        if let Some(existing) = children.get(name.as_ref())
            && (implicit && existing.folder || !directory)
        {
            continue;
        }
        let entry = Entry::new(
            folder.join(first),
            name.to_string(),
            directory,
            name.starts_with('.'),
            !directory && file.is_symlink(),
            (!directory).then(|| file.size()),
            if implicit {
                None
            } else {
                file.last_modified().and_then(Modified)
            },
        );
        children.insert(name.into_owned(), entry);
    }
    if !found {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Folder missing from ZIP.",
        ));
    }
    Ok(children.into_values().collect())
}

// Match the displayed address again when reopening. Bound actual output even for a false size.
pub fn Read(root: &Path, path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(root)?))?;
    let relative = path.strip_prefix(root).map_err(io::Error::other)?;
    let index = archive
        .file_names()
        .position(|name| name.ok().and_then(|s| Member(&s)).as_deref() == Some(relative))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "File missing from ZIP."))?;
    let entry = archive.by_index_data(index)?;
    if entry.is_dir() || entry.is_symlink() || entry.encrypted() {
        return Err(io::Error::other(
            "Only unencrypted regular files can be previewed.",
        ));
    }
    let size = entry.size();
    if size > limit {
        return Err(io::Error::other("ZIP entry too large to preview."));
    }
    let mut bytes = Vec::new();
    archive
        .by_index(index)?
        .take(size + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != size {
        return Err(io::Error::other("Incorrect ZIP entry size."));
    }
    Ok(bytes)
}

// ZIP names from foreign platforms cannot select an absolute path or a parent directory.
#[test]
fn MemberPaths() {
    for name in [
        "../x",
        "/a",
        r"\x",
        r"docs\..\x",
        "C:/x",
        "x:stream",
        "a\0b",
        "./",
    ] {
        assert_eq!(Member(name), None);
    }
    assert_eq!(
        Member(r".\docs//file.txt"),
        Some(Path::new("docs").join("file.txt"))
    );
}

//-------------------------------------------------------------------------------------------------
