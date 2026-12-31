// search.rs ------------------------------------------------------------------------------------------------------
use crate::pedestel::flux::replacement;
use regex::{Regex, RegexBuilder};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

// Single-file and folder-wide regex search and replacement built on Flux templates.

const FILE_LIMIT: usize = 4 * 1024 * 1024;
const REPLACEMENT_TOO_LARGE: &str = "Replacement exceeds 4 MiB.";
const MAX_HITS: usize = 20_000;
const SNAPSHOT_LIMIT: usize = 64 * 1024 * 1024;

pub fn read(path: &Path) -> io::Result<String> {
    let meta = fs::symlink_metadata(path)?;
    if crate::files::is_link(&meta) || !meta.is_file() || meta.len() > FILE_LIMIT as u64 {
        return Err(io::Error::other(
            "Choose a regular UTF-8 text file up to 4 MiB.",
        ));
    }
    let mut s = String::new();
    File::open(path)?
        .take(FILE_LIMIT as u64 + 1)
        .read_to_string(&mut s)?;
    if s.contains('\0') || s.len() > FILE_LIMIT {
        return Err(io::Error::other("Binary or oversized file."));
    }
    Ok(s)
}

pub fn save(path: &Path, original: &str, next: &str) -> io::Result<()> {
    if next.len() > FILE_LIMIT {
        return Err(io::Error::other("The edited file exceeds 4 MiB."));
    }
    let meta = fs::symlink_metadata(path)?;
    if meta.permissions().readonly() {
        return Err(io::Error::other("File is read-only."));
    }
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    temp.write_all(next.as_bytes())?;
    temp.as_file().set_permissions(meta.permissions())?;
    temp.as_file().sync_all()?;
    if read(path)? != original {
        return Err(io::Error::other(
            "File changed on disk. Reopen it before saving.",
        ));
    }
    temp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Search pattern and matching options shared by editor and folder search.
#[derive(Default, Clone, PartialEq)]
pub struct Query {
    pub find: String,
    pub case: bool,
    pub whole: bool,
    pub regex: bool,
}

impl Query {
    pub fn compile(&self) -> Result<Regex, String> {
        if self.find.is_empty() {
            return Err("Enter search text.".into());
        }
        let mut pattern = if self.regex {
            self.find.clone()
        } else {
            regex::escape(&self.find)
        };
        if self.whole {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.case)
            .multi_line(true)
            .crlf(true)
            .build()
            .map_err(|e| e.to_string())
    }

    pub fn replace(
        &self,
        text: &str,
        replacement: &str,
        preserve: bool,
        only: Option<usize>,
    ) -> Result<String, String> {
        let re = self.compile()?;
        let groups = u32::try_from(re.captures_len()).unwrap_or(u32::MAX);
        let template = replacement::Template::New(replacement, self.regex, groups);
        let mut output = String::new();
        let mut end = 0;
        for (i, groups) in re.captures_iter(text).enumerate() {
            if only.is_some_and(|n| n != i) {
                continue;
            }
            let m = groups.get(0).unwrap();
            output.push_str(&text[end..m.start()]);
            template
                .Append(&mut output, &groups, preserve, FILE_LIMIT)
                .map_err(|()| REPLACEMENT_TOO_LARGE)?;
            end = m.end();
            if only.is_some() {
                break;
            }
        }
        output.push_str(&text[end..]);
        if output.len() > FILE_LIMIT {
            return Err(REPLACEMENT_TOO_LARGE.into());
        }
        Ok(output)
    }
}

/// Snapshot of one file matched during a folder scan and whether it is included.
pub struct FileMatch {
    pub path: PathBuf,
    pub original: String,
    pub matches: Vec<Range<usize>>,
    pub included: bool,
}

/// Aggregate results and limit flags returned by a folder scan.
#[derive(Default)]
pub struct Results {
    pub files: Vec<FileMatch>,
    pub skipped: usize,
    pub limited: bool,
}

pub fn scan(folder: &Path, re: &Regex, cancel: Arc<AtomicBool>) -> Results {
    let mut result = Results::default();
    let mut bytes = 0;
    let mut total = 0;
    let entries = walkdir::WalkDir::new(folder)
        .follow_root_links(false)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| {
            if e.file_type().is_dir()
                && !e.metadata().is_ok_and(|meta| !crate::files::is_link(&meta))
            {
                return false;
            }
            e.depth() == 0
                || !matches!(
                    e.file_name().to_str(),
                    Some(".git" | ".svn" | ".hg" | "target" | "node_modules")
                )
        });
    for entry in entries {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(item) = entry else {
            result.skipped += 1;
            continue;
        };
        if !item.file_type().is_file() {
            continue;
        }
        let Ok(original) = read(item.path()) else {
            result.skipped += 1;
            continue;
        };
        let matches: Vec<_> = re
            .find_iter(&original)
            .take(MAX_HITS - total + 1)
            .map(|m| m.range())
            .collect();
        if matches.is_empty() {
            continue;
        }
        total += matches.len();
        bytes += original.len();
        if total > MAX_HITS || bytes > SNAPSHOT_LIMIT {
            result.limited = true;
            break;
        }
        result.files.push(FileMatch {
            path: item.into_path(),
            original,
            matches,
            included: true,
        });
    }
    result
}

pub fn replace_files(result: Results, query: Query, replacement: String, preserve: bool) -> String {
    let mut changed = 0;
    let mut errors = vec![];
    for file in result.files.into_iter().filter(|f| f.included) {
        let outcome = query
            .replace(&file.original, &replacement, preserve, None)
            .and_then(|next| {
                if next == file.original {
                    return Ok(false);
                }
                save(&file.path, &file.original, &next).map_err(|e| e.to_string())?;
                Ok(true)
            });
        match outcome {
            Ok(true) => changed += 1,
            Ok(false) => {}
            Err(e) => errors.push(format!("{} — {e}", file.path.display())),
        }
    }
    let mut note = format!("Updated {changed} files.");
    if let Some(first) = errors.first() {
        note.push_str(&format!(" Skipped {}. {first}", errors.len()));
    }
    note
}

//-------------------------------------------------------------------------------------------------
