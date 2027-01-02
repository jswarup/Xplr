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
    path.ancestors()
        .filter(|p| Supported(p))
        .filter(|p| p.is_file())
        .last()
}

// Reject Windows drive prefixes while still allowing colons inside Unix member names (e.g. timestamps).
fn IsDrivePrefix(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

// Interpret both ZIP separators consistently and reject ambiguous or escaping addresses.
fn Member(name: &str) -> Option<PathBuf> {
    if name.starts_with(['/', '\\']) || name.contains('\0') || IsDrivePrefix(name) {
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

/// Read-only metadata snapshot for a single ZIP member.
pub struct MemberInfo {
    pub size: u64,
    pub compressed_size: u64,
    pub modified: Option<SystemTime>,
    pub compression: String,
    pub encrypted: bool,
    pub symlink: bool,
}

// List only immediate child folders without formatting full Entry records for sibling files.
pub fn ListFolders(root: &Path, folder: &Path) -> io::Result<Vec<(PathBuf, bool)>> {
    let archive = ZipArchive::new(BufReader::new(File::open(root)?))?;
    let prefix = folder.strip_prefix(root).map_err(io::Error::other)?;
    let mut found = prefix.as_os_str().is_empty();
    let mut dirs = BTreeMap::<String, (PathBuf, bool)>::new();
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
        if !implicit && !file.is_dir() {
            continue;
        }
        let name = first.to_string_lossy();
        let key = name.to_lowercase();
        let hidden = name.starts_with('.');
        dirs.entry(key)
            .or_insert_with(|| (folder.join(first), hidden));
    }
    if !found {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Folder missing from ZIP.",
        ));
    }
    Ok(dirs.into_values().collect())
}

// Prefer regular files over earlier directory, symlink or encrypted duplicates with the same path.
fn FindMember(archive: &ZipArchive<BufReader<File>>, relative: &Path) -> io::Result<usize> {
    let mut fallback = None;
    for (index, name) in archive.file_names().enumerate() {
        if name.ok().and_then(|s| Member(&s)).as_deref() != Some(relative) {
            continue;
        }
        let entry = archive.by_index_data(index)?;
        if !entry.is_dir() && !entry.is_symlink() && !entry.encrypted() {
            return Ok(index);
        }
        if fallback.is_none() {
            fallback = Some(index);
        }
    }
    fallback.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "File missing from ZIP."))
}

// Return member metadata without decompressing the entry payload.
pub fn Stat(root: &Path, path: &Path) -> io::Result<MemberInfo> {
    let archive = ZipArchive::new(BufReader::new(File::open(root)?))?;
    let relative = path.strip_prefix(root).map_err(io::Error::other)?;
    let index = FindMember(&archive, relative)?;
    let entry = archive.by_index_data(index)?;
    Ok(MemberInfo {
        size: entry.size(),
        compressed_size: entry.compressed_size(),
        modified: entry.last_modified().and_then(Modified),
        compression: format!("{:?}", entry.compression()),
        encrypted: entry.encrypted(),
        symlink: entry.is_symlink(),
    })
}

// Match the displayed address again when reopening. Bound actual output even for a false size.
pub fn Read(root: &Path, path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(root)?))?;
    let relative = path.strip_prefix(root).map_err(io::Error::other)?;
    let index = FindMember(&archive, relative)?;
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
        .take(size.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 != size {
        return Err(io::Error::other("Incorrect ZIP entry size."));
    }
    Ok(bytes)
}

// Validate a text candidate against the first chunk before decompressing the rest of the entry.
pub fn ReadText(root: &Path, path: &Path, limit: u64) -> io::Result<String> {
    const SNIFF_LEN: u64 = 8 * 1024;
    let mut archive = ZipArchive::new(BufReader::new(File::open(root)?))?;
    let relative = path.strip_prefix(root).map_err(io::Error::other)?;
    let index = FindMember(&archive, relative)?;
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
    let mut reader = archive.by_index(index)?.take(size.saturating_add(1));
    let mut bytes = Vec::with_capacity(size.min(SNIFF_LEN) as usize);
    let mut chunk = (&mut reader).take(SNIFF_LEN);
    chunk.read_to_end(&mut bytes)?;
    if bytes.contains(&0) {
        return Err(io::Error::other(
            "Choose a UTF-8 text file or a supported image.",
        ));
    }
    if size > SNIFF_LEN
        && let Err(err) = std::str::from_utf8(&bytes)
        && err.error_len().is_some()
    {
        return Err(io::Error::other(
            "Choose a UTF-8 text file or a supported image.",
        ));
    }
    reader.read_to_end(&mut bytes)?;
    if bytes.len() as u64 != size {
        return Err(io::Error::other("Incorrect ZIP entry size."));
    }
    String::from_utf8(bytes)
        .ok()
        .filter(|s| !s.contains('\0'))
        .ok_or_else(|| io::Error::other("Choose a UTF-8 text file or a supported image."))
}

// ZIP names from foreign platforms cannot select an absolute path or a parent directory.
#[test]
fn MemberPaths() {
    for name in ["../x", "/a", r"\x", r"docs\..\x", "C:/x", "a\0b", "./"] {
        assert_eq!(Member(name), None);
    }
    assert_eq!(
        Member(r".\docs//file.txt"),
        Some(Path::new("docs").join("file.txt"))
    );
    assert_eq!(
        Member("logs/2026-01-02T12:00:00.log"),
        Some(Path::new("logs").join("2026-01-02T12:00:00.log"))
    );
}

#[test]
fn FoldersStatAndTextValidation() {
    use std::io::Write;
    use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
    let dir = tempfile::tempdir().unwrap();
    let zip_path = dir.path().join("meta.zip");
    {
        let mut zip = ZipWriter::new(File::create(&zip_path).unwrap());
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("logs/2026-01-02T12:00:00.log", opts)
            .unwrap();
        zip.write_all(b"hello zip").unwrap();
        zip.start_file("blob.bin", opts).unwrap();
        zip.write_all(b"abc\0def").unwrap();
        zip.finish().unwrap();
    }
    let folders = ListFolders(&zip_path, &zip_path).unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0].0, zip_path.join("logs"));
    let log = zip_path.join("logs").join("2026-01-02T12:00:00.log");
    let info = Stat(&zip_path, &log).unwrap();
    assert_eq!(info.size, 9);
    assert!(!info.encrypted && !info.symlink);
    assert_eq!(ReadText(&zip_path, &log, 1024).unwrap(), "hello zip");
    assert!(ReadText(&zip_path, &zip_path.join("blob.bin"), 1024).is_err());
}

//-------------------------------------------------------------------------------------------------
