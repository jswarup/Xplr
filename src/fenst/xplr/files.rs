// files.rs -------------------------------------------------------------------------------------------------------
use std::{
    ffi::OsString,
    fs::{self, File, Metadata},
    io,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

use chrono::{DateTime, Local};

// Filesystem entry metadata, validation, clipboard operations and formatting helpers.

/// Metadata record for a single folder entry shown in the listing.
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub key: String,
    pub folder: bool,
    pub hidden: bool,
    pub link: bool,
    pub kind: String,
    pub size: Option<u64>,
    pub modified: Option<SystemTime>,
    pub date: String,
}

pub fn is_link(meta: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

fn hidden(name: &str, _meta: Option<&Metadata>) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_HIDDEN;
        if _meta.is_some_and(|m| m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0) {
            return true;
        }
    }
    name.starts_with('.')
}

impl Entry {
    fn read(item: fs::DirEntry) -> Self {
        let path = item.path();
        let name = item.file_name().to_string_lossy().into_owned();
        let meta = item.metadata().ok();
        let link = meta.as_ref().is_some_and(is_link);
        let folder = meta.as_ref().is_some_and(Metadata::is_dir) || (link && path.is_dir());
        let size = meta.as_ref().filter(|m| m.is_file()).map(Metadata::len);
        let modified = meta.as_ref().and_then(|m| m.modified().ok());
        let hidden = hidden(&name, meta.as_ref());
        Self::new(path, name, folder, hidden, link, size, modified)
    }

    // Format both filesystem and archive metadata without probing virtual paths.
    pub(super) fn new(
        path: PathBuf,
        name: String,
        folder: bool,
        hidden: bool,
        link: bool,
        size: Option<u64>,
        modified: Option<SystemTime>,
    ) -> Self {
        let date = modified.map_or_else(
            || "—".into(),
            |time| {
                DateTime::<Local>::from(time)
                    .format("%d %b %Y, %H:%M")
                    .to_string()
            },
        );
        let kind = if link {
            "Link".into()
        } else if folder {
            "Folder".into()
        } else if let Some(ext) = path
            .extension()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
        {
            format!("{} file", ext.to_uppercase())
        } else {
            "File".into()
        };
        Self {
            path,
            key: name.to_lowercase(),
            hidden,
            name,
            folder,
            link,
            size,
            modified,
            date,
            kind,
        }
    }
}

pub fn list(path: &Path) -> io::Result<Vec<Entry>> {
    if crate::platform::is_pc(path) {
        return Ok(crate::platform::drives()
            .into_iter()
            .map(|path| {
                let name = path.display().to_string();
                Entry {
                    kind: crate::platform::drive_kind(&path).into(),
                    path,
                    key: name.to_lowercase(),
                    name,
                    folder: true,
                    hidden: false,
                    link: false,
                    size: None,
                    modified: None,
                    date: String::new(),
                }
            })
            .collect());
    }
    fs::read_dir(path)?
        .map(|item| item.map(Entry::read))
        .collect()
}

pub fn folders(path: &Path) -> io::Result<Vec<(PathBuf, bool)>> {
    if let Some(root) = crate::archive::Root(path) {
        let mut dirs: Vec<_> = crate::archive::List(root, path)?
            .into_iter()
            .filter(|e| e.folder)
            .collect();
        dirs.sort_by(|a, b| a.key.cmp(&b.key));
        return Ok(dirs.into_iter().map(|e| (e.path, e.hidden)).collect());
    }
    if crate::platform::is_pc(path) {
        return Ok(crate::platform::drives()
            .into_iter()
            .map(|p| (p, false))
            .collect());
    }
    let mut dirs = Vec::new();
    for item in fs::read_dir(path)?.flatten() {
        let Ok(meta) = item.metadata() else { continue };
        if meta.is_dir() || (meta.is_symlink() && item.path().is_dir()) {
            dirs.push((
                item.path(),
                hidden(&item.file_name().to_string_lossy(), Some(&meta)),
            ));
        }
    }
    dirs.sort_by_cached_key(|(p, _)| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    });
    Ok(dirs)
}

pub fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut n = bytes as f64;
    for unit in ["KB", "MB", "GB", "TB", "PB", "EB"] {
        n /= 1024.0;
        if n < 1024.0 {
            return format!("{n:.1} {unit}");
        }
    }
    unreachable!()
}

pub fn validate_name(name: &str) -> io::Result<()> {
    if name.trim().is_empty()
        || name.contains(['/', '\\', '\0'])
        || !matches!(
            Path::new(name).components().next(),
            Some(Component::Normal(_))
        )
    {
        return Err(io::Error::other("Enter a single file or folder name."));
    }
    #[cfg(windows)]
    if name.ends_with([' ', '.']) || name.contains([':', '*', '?', '"', '<', '>', '|']) {
        return Err(io::Error::other(
            "This name contains characters Windows does not allow.",
        ));
    }
    Ok(())
}

//-------------------------------------------------------------------------------------------------

/// Internal clipboard record holding copied or cut paths.
#[derive(Clone)]
pub struct Clipboard {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
}

/// Filesystem mutation requested by the user and executed off the UI thread.
pub enum Change {
    NewFolder(String),
    Rename(PathBuf, String),
    Paste(Clipboard),
    Move(Vec<PathBuf>, PathBuf),
    Trash(Vec<PathBuf>),
}

impl Change {
    pub fn apply(self, folder: &Path) -> io::Result<Vec<PathBuf>> {
        if crate::platform::is_pc(folder) {
            return Err(io::Error::other("Choose a drive first."));
        }
        match self {
            Self::NewFolder(name) => {
                validate_name(&name)?;
                let path = folder.join(name);
                fs::create_dir(&path)?;
                Ok(vec![path])
            }
            Self::Rename(from, name) => {
                validate_name(&name)?;
                let to = folder.join(name);
                if from.as_os_str() != to.as_os_str() {
                    renamore::rename_exclusive(from, &to)?;
                }
                Ok(vec![to])
            }
            Self::Trash(paths) => {
                trash::delete_all(paths).map_err(io::Error::other)?;
                Ok(Vec::new())
            }
            Self::Paste(clipboard) => {
                let mut pasted = Vec::new();
                for from in clipboard.paths {
                    match paste_one(&from, folder, clipboard.cut) {
                        Ok(to) => pasted.push(to),
                        Err(err) => {
                            return Err(io::Error::other(format!(
                                "Stopped after {} items. Could not transfer {}. {err}",
                                pasted.len(),
                                from.display()
                            )));
                        }
                    }
                }
                Ok(pasted)
            }
            Self::Move(paths, target) => {
                if !target.is_dir() {
                    return Err(io::Error::other("Choose an existing destination folder."));
                }
                Self::Paste(Clipboard { paths, cut: true }).apply(&target)
            }
        }
    }
}

fn paste_one(from: &Path, folder: &Path, cut: bool) -> io::Result<PathBuf> {
    let name = from
        .file_name()
        .ok_or_else(|| io::Error::other("Invalid source"))?;
    let mut to = folder.join(name);
    if cut {
        if from != to {
            // Cross-device moves fail safely, keeping the original in place.
            renamore::rename_exclusive(from, &to)?;
        }
        return Ok(to);
    }

    let meta = fs::symlink_metadata(from)?;
    if meta.is_dir() && folder.canonicalize()?.starts_with(from.canonicalize()?) {
        return Err(io::Error::other("Cannot copy a folder into itself."));
    }
    if from == to {
        let mut stem = OsString::from(if meta.is_dir() {
            name
        } else {
            from.file_stem().unwrap_or(name)
        });
        stem.push(" - Copy");
        if !meta.is_dir()
            && let Some(ext) = from.extension()
        {
            stem.push(".");
            stem.push(ext);
        }
        to = folder.join(stem);
    }
    match fs::symlink_metadata(&to) {
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "Destination already exists.",
            ));
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    // Publish only a complete copy. The staging directory cleans up on failure.
    let staging = tempfile::Builder::new()
        .prefix(".xplr-")
        .tempdir_in(folder)?;
    let staged = staging.path().join("item");
    copy_tree(
        from,
        &staged,
        &same_file::Handle::from_path(staging.path())?,
    )?;
    renamore::rename_exclusive(staged, &to)?;
    Ok(to)
}

fn copy_tree(from: &Path, to: &Path, staging: &same_file::Handle) -> io::Result<()> {
    let meta = fs::symlink_metadata(from)?;
    if is_link(&meta) {
        return Err(io::Error::other(format!(
            "Copying links is unsupported ({})",
            from.display()
        )));
    }
    if meta.is_dir() {
        // Catch case-insensitive aliases without opening restricted ancestors.
        if &same_file::Handle::from_path(from)? == staging {
            return Err(io::Error::other("Cannot copy a folder into itself."));
        }
        fs::create_dir(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy_tree(&entry.path(), &to.join(entry.file_name()), staging)?;
        }
    } else if meta.is_file() {
        let mut input = File::open(from)?;
        let mut output = File::create_new(to)?;
        io::copy(&mut input, &mut output)?;
        output.sync_all()?;
        output.set_permissions(meta.permissions())?;
    } else {
        return Err(io::Error::other(
            "Only ordinary files and folders can be copied.",
        ));
    }
    Ok(())
}

//-------------------------------------------------------------------------------------------------
